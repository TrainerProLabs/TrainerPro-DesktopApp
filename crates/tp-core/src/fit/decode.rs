//! Decode the standard activity subset without filesystem, clock, or timezone access.
//! fitparser owns message framing, definitions, base types and invalid sentinels.
//! Extended file headers are CRC-validated and adapted before message decoding.
//! We interpret raw standard fields explicitly: profile component expansion must not
//! replace an explicitly recorded enhanced speed or confuse developer fields with it.

use super::profile::*;
use fitparser::{
    de::{FitDataMessage, FitObject, FitStreamProcessor},
    Value,
};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

pub const FIT_DECODER_VERSION: &str = "tp-fit-activity/10;fitparser/0.11.0";
const MIN_HEADER_SIZE: usize = 12;
const CRC_HEADER_SIZE: usize = 14;
const CRC_SIZE: usize = 2;
const MAX_BYTES: usize = 32 * 1024 * 1024;
const MAX_RECORDS: usize = 200_000;
const MAX_MESSAGES: usize = 500_000;
// Bounded producer compatibility, not a correction of the recorded duration.
// Watches can write their last records and timer stop seconds after the declared end.
// Retain late timestamps verbatim; consumers must clip calculations to the session.
const MAX_TERMINAL_TIMESTAMP_EXCESS_SECONDS: f64 = 60.0;
const RUNNING_STEPS_PER_CYCLE: f64 = 2.0;
pub(super) const TIMESTAMP: u8 = 253;
const MILLISECONDS_PER_SECOND: f64 = 1000.0;
const SPORT_RUNNING: f64 = 1.0;
// Sessions without cycling or running semantics: gym, class and catch-all profiles.
const SPORT_GENERIC: f64 = 0.0;
const SPORT_FITNESS_EQUIPMENT: f64 = 4.0;
const SPORT_TRAINING: f64 = 10.0;
const SPORT_HIIT: f64 = 62.0;
const ENHANCED_SPEED: u8 = 73;
const ENHANCED_ALTITUDE: u8 = 78;
const FRACTIONAL_CADENCE: u8 = 53;
const FRACTIONAL_CADENCE_SCALE: f64 = 128.0;
const MSG_FIELD_DESCRIPTION: u16 = 206;
const COMPRESSED_TIMESTAMP_MASK: u32 = 31;
const COMPRESSED_TIMESTAMP_PERIOD: u32 = 32;

const MSG_USER_PROFILE: u16 = 3;
const MSG_ZONES_TARGET: u16 = 7;
const MSG_WORKOUT: u16 = 26;
const MSG_WORKOUT_STEP: u16 = 27;
const USER_PROFILE_WEIGHT: u8 = 4;
const ZONES_TARGET_FTP: u8 = 3;
const WEIGHT_SCALE: f64 = 10.0;
const LAP_WORKOUT_STEP_INDEX: u8 = 71;
// device_info fields read for the sensor list; the serial number is never read.
const DEVICE_INFO_PRODUCT: u8 = 4;
const SOURCE_ANT: f64 = 0.0;
const SOURCE_ANTPLUS: f64 = 1.0;
const SOURCE_BLUETOOTH: f64 = 2.0;
const SOURCE_BLUETOOTH_LOW_ENERGY: f64 = SOURCE_TYPE_BLUETOOTH_LOW_ENERGY as f64;
const SOURCE_WIFI: f64 = 4.0;
const SOURCE_LOCAL: f64 = SOURCE_TYPE_LOCAL as f64;
// device_type is dynamic: its meaning depends on source_type.
const ANTPLUS_HEART_RATE: f64 = 120.0;
const BLE_HEART_RATE: f64 = BLE_DEVICE_TYPE_HEART_RATE as f64;
const LOCAL_WRIST_HEART_RATE: f64 = 10.0;
/// Manufacturers whose product field is a Garmin product number.
const GARMIN_PRODUCT_MANUFACTURERS: [u16; 4] = [1, 13, 15, 89];
const MAX_SENSORS: usize = 10_000;
#[derive(Debug, thiserror::Error)]
pub enum FitDecodeError {
    #[error("Invalid FIT framing, checksum, or message encoding")]
    InvalidEncoding,
    #[error("FIT activity exceeds decoding limits")]
    LimitExceeded,
    #[error("Expected one cycling, running or training FIT activity session")]
    UnsupportedActivity,
    #[error("FIT message is missing a required timestamp")]
    MissingTimestamp,
    #[error("FIT session has missing or invalid elapsed duration")]
    InvalidDuration,
    #[error("FIT compressed timestamp has no valid reference or overflows")]
    InvalidCompressedTimestamp,
    #[error("FIT record timestamp is outside the supported session bounds")]
    RecordOutsideSession,
    #[error("Multiple FIT records share a timestamp; subsecond ordering is unsupported")]
    RepeatedRecordTimestamp,
    #[error("FIT record timestamps move backwards")]
    BackwardsRecordTimestamp,
    #[error("FIT timer event timestamp is outside the supported session bounds")]
    TimerOutsideSession,
}

impl FitDecodeError {
    /// Fixed diagnostics only: never includes file contents, paths, or identifiers.
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidEncoding => "fit_invalid_encoding",
            Self::LimitExceeded => "fit_limit_exceeded",
            Self::UnsupportedActivity => "fit_unsupported_activity",
            Self::MissingTimestamp => "fit_missing_timestamp",
            Self::InvalidDuration => "fit_invalid_duration",
            Self::InvalidCompressedTimestamp => "fit_invalid_compressed_timestamp",
            Self::RecordOutsideSession => "fit_record_outside_session",
            Self::RepeatedRecordTimestamp => "fit_record_timestamp_repeated",
            Self::BackwardsRecordTimestamp => "fit_record_timestamp_backwards",
            Self::TimerOutsideSession => "fit_timer_outside_session",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FitSport {
    Cycling,
    Running,
    /// FIT generic, fitness equipment, training or HIIT session. Cadence has no
    /// agreed unit here and is not decoded.
    Training,
}

/// Device-reported session or lap totals. Reported values are evidence written by
/// the recording device, not recalculations; absent fields stay `None`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FitSummary {
    pub elapsed_seconds: Option<f64>,
    pub timer_seconds: Option<f64>,
    pub distance_meters: Option<f64>,
    pub mean_power_watts: Option<f64>,
    pub mean_heart_rate_bpm: Option<f64>,
    #[serde(default)]
    pub normalized_power_watts: Option<f64>,
    #[serde(default)]
    pub max_power_watts: Option<f64>,
    #[serde(default)]
    pub max_heart_rate_bpm: Option<f64>,
    #[serde(default)]
    pub total_ascent_meters: Option<f64>,
    #[serde(default)]
    pub total_descent_meters: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecodedRecord {
    pub elapsed_seconds: f64,
    pub power_watts: Option<f64>,
    pub heart_rate_bpm: Option<f64>,
    pub speed_meters_per_second: Option<f64>,
    /// Cycling revolutions/minute or running steps/minute (both feet). Absent
    /// for training sessions.
    pub cadence: Option<f64>,
    /// Device-recorded cumulative distance from the session start.
    #[serde(default)]
    pub distance_meters: Option<f64>,
    /// Device-recorded altitude, preferring the explicit enhanced field.
    #[serde(default)]
    pub altitude_meters: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecodedLap {
    #[serde(default)]
    pub workout_step_index: Option<u16>,
    pub number: usize,
    pub start_seconds: Option<f64>,
    pub end_seconds: Option<f64>,
    pub usable_window_bounds: bool,
    pub summary: FitSummary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimerState {
    Active,
    Paused,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimerEvent {
    pub elapsed_seconds: f64,
    pub state: TimerState,
}

/// How a device_info entry reached the recording device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FitSensorSource {
    Ant,
    Antplus,
    Bluetooth,
    BluetoothLowEnergy,
    Wifi,
    /// Built into the recording device.
    Local,
    /// Absent or unrecognized source type.
    Unknown,
}

/// One device_info entry as recorded. Devices write a snapshot of every
/// connected sensor at session events, so one sensor usually appears several
/// times. Serial numbers are not decoded.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FitSensor {
    /// Seconds from session start; absent when the entry has no timestamp.
    pub elapsed_seconds: Option<f64>,
    /// 0 is the recording device itself.
    pub device_index: Option<u8>,
    pub source: FitSensorSource,
    /// The device type names a heart-rate sensor for its source: ANT+ or BLE
    /// heart rate, the built-in wrist sensor, or ANT+ heart rate in files
    /// that omit the source type.
    pub heart_rate: bool,
    /// Profile manufacturer name, else its number.
    pub manufacturer: Option<String>,
    /// Profile product name for Garmin product numbers, else the number.
    pub product: Option<String>,
    /// Free text the device wrote, when present.
    pub product_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecodedActivity {
    #[serde(default)]
    pub instructions: Option<super::instructions::FitInstructions>,
    #[serde(default)]
    pub execution_ftp_watts: Option<f64>,
    #[serde(default)]
    pub rider_weight_kg: Option<f64>,
    pub start_unix_seconds: i64,
    pub duration_seconds: f64,
    pub sport: FitSport,
    pub summary: FitSummary,
    pub records: Vec<DecodedRecord>,
    pub laps: Vec<DecodedLap>,
    pub timer_events: Vec<TimerEvent>,
    #[serde(default)]
    pub sensors: Vec<FitSensor>,
}

impl DecodedActivity {
    /// Maximum recorded terminal excess, without extending or shifting the session.
    pub fn terminal_timestamp_excess_seconds(&self) -> f64 {
        self.records
            .last()
            .map(|r| r.elapsed_seconds)
            .into_iter()
            .chain(self.timer_events.last().map(|e| e.elapsed_seconds))
            .fold(self.duration_seconds, f64::max)
            - self.duration_seconds
    }
}

pub(super) fn number(message: &FitDataMessage, field: u8) -> Option<f64> {
    let value = match message.fields().get(&field)? {
        Value::Enum(v) | Value::UInt8(v) | Value::Byte(v) => f64::from(*v),
        Value::UInt16(v) => f64::from(*v),
        Value::UInt32(v) | Value::UInt32z(v) => f64::from(*v),
        Value::Float32(v) => f64::from(*v),
        Value::Float64(v) => *v,
        _ => return None,
    };
    (value.is_finite() && value >= 0.0).then_some(value)
}

fn timestamp(message: &FitDataMessage, field: u8) -> Option<u32> {
    match message.fields().get(&field) {
        Some(Value::UInt32(v)) => Some(*v),
        _ => None,
    }
}

fn text(message: &FitDataMessage, field: u8) -> Option<String> {
    match message.fields().get(&field) {
        Some(Value::String(v)) => {
            let v = v.trim_matches(char::from(0)).trim();
            (!v.is_empty()).then(|| v.to_owned())
        }
        _ => None,
    }
}

fn sensor(message: &FitDataMessage, elapsed_seconds: Option<f64>) -> FitSensor {
    use fitparser::profile::field_types::{GarminProduct, Manufacturer};
    let source_type = number(message, DEVICE_INFO_SOURCE_TYPE);
    let source = match source_type {
        Some(SOURCE_ANT) => FitSensorSource::Ant,
        Some(SOURCE_ANTPLUS) => FitSensorSource::Antplus,
        Some(SOURCE_BLUETOOTH) => FitSensorSource::Bluetooth,
        Some(SOURCE_BLUETOOTH_LOW_ENERGY) => FitSensorSource::BluetoothLowEnergy,
        Some(SOURCE_WIFI) => FitSensorSource::Wifi,
        Some(SOURCE_LOCAL) => FitSensorSource::Local,
        _ => FitSensorSource::Unknown,
    };
    let device_type = number(message, DEVICE_INFO_DEVICE_TYPE);
    let heart_rate = matches!(
        (source_type, device_type),
        (Some(SOURCE_ANTPLUS) | None, Some(ANTPLUS_HEART_RATE))
            | (Some(SOURCE_BLUETOOTH_LOW_ENERGY), Some(BLE_HEART_RATE))
            | (Some(SOURCE_LOCAL), Some(LOCAL_WRIST_HEART_RATE))
    );
    // Unknown profile values display as "unknown_variant_<n>"; keep the number.
    let named = |name: String, id: u16| {
        if name.starts_with("unknown") {
            id.to_string()
        } else {
            name
        }
    };
    let manufacturer_id = number(message, DEVICE_INFO_MANUFACTURER).map(|v| v as u16);
    let product = number(message, DEVICE_INFO_PRODUCT).map(|v| {
        let id = v as u16;
        if manufacturer_id.is_some_and(|m| GARMIN_PRODUCT_MANUFACTURERS.contains(&m)) {
            named(GarminProduct::from(id).to_string(), id)
        } else {
            id.to_string()
        }
    });
    FitSensor {
        elapsed_seconds,
        device_index: number(message, DEVICE_INFO_DEVICE_INDEX).map(|v| v as u8),
        source,
        heart_rate,
        manufacturer: manufacturer_id.map(|id| named(Manufacturer::from(id).to_string(), id)),
        product,
        product_name: text(message, DEVICE_INFO_PRODUCT_NAME),
    }
}

fn summary(message: &FitDataMessage, lap: bool) -> FitSummary {
    // Lap and session messages share field numbers for timing and distance but
    // not for the remaining totals.
    let field = |lap_field: u8, session_field: u8| {
        number(message, if lap { lap_field } else { session_field })
    };
    FitSummary {
        elapsed_seconds: number(message, SESSION_TOTAL_ELAPSED_TIME)
            .map(|v| v / MILLISECONDS_PER_SECOND),
        timer_seconds: number(message, SESSION_TOTAL_TIMER_TIME)
            .map(|v| v / MILLISECONDS_PER_SECOND),
        distance_meters: number(message, SESSION_TOTAL_DISTANCE).map(|v| v / DISTANCE_SCALE),
        mean_power_watts: field(LAP_AVG_POWER, SESSION_AVG_POWER),
        mean_heart_rate_bpm: field(LAP_AVG_HEART_RATE, SESSION_AVG_HEART_RATE),
        normalized_power_watts: field(LAP_NORMALIZED_POWER, SESSION_NORMALIZED_POWER),
        max_power_watts: field(LAP_MAX_POWER, SESSION_MAX_POWER),
        max_heart_rate_bpm: field(LAP_MAX_HEART_RATE, SESSION_MAX_HEART_RATE),
        total_ascent_meters: field(LAP_TOTAL_ASCENT, SESSION_TOTAL_ASCENT),
        total_descent_meters: field(LAP_TOTAL_DESCENT, SESSION_TOTAL_DESCENT),
    }
}

/// The raw message layer shared by activity decoding and full-field comparison.
/// Only timestamps are expanded. Definition details are retained for callers
/// that need to reject fields fitparser cannot represent unambiguously.
pub(super) struct FitStream<'a> {
    bytes: Cow<'a, [u8]>,
    position: usize,
    processor: FitStreamProcessor,
    base_timestamp: Option<u32>,
    messages: usize,
    crc_seen: bool,
}

fn validated_envelope(bytes: &[u8]) -> Result<Cow<'_, [u8]>, FitDecodeError> {
    use FitDecodeError::*;
    if bytes.len() > MAX_BYTES {
        return Err(LimitExceeded);
    }
    if bytes.len() < MIN_HEADER_SIZE + CRC_SIZE
        || usize::from(bytes[0]) < MIN_HEADER_SIZE
        || &bytes[8..12] != b".FIT"
    {
        return Err(InvalidEncoding);
    }
    // Establish integrity before interpreting domain fields: a damaged sport or
    // timestamp byte must not be reported as a supported-format limitation.
    if super::checksum(bytes) != 0 {
        return Err(InvalidEncoding);
    }
    let data_size = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
    let header_size = usize::from(bytes[0]);
    if header_size
        .checked_add(data_size)
        .and_then(|n| n.checked_add(CRC_SIZE))
        != Some(bytes.len())
    {
        return Err(InvalidEncoding);
    }
    // fitparser 0.11 reads only 12 or 14 header bytes, even when the declared
    // size is larger. Like Garmin's C++ decoder, treat unknown header bytes as
    // opaque and validate the CRC over the entire original file. Only then
    // adapt the envelope to a legacy header; message bytes remain unchanged.
    // https://github.com/garmin/fit-cpp-sdk/blob/main/src/fit_decode.cpp
    if header_size == MIN_HEADER_SIZE || header_size == CRC_HEADER_SIZE {
        return Ok(Cow::Borrowed(bytes));
    }
    let mut normalized = Vec::with_capacity(MIN_HEADER_SIZE + data_size + CRC_SIZE);
    normalized.extend_from_slice(&bytes[..MIN_HEADER_SIZE]);
    normalized[0] = MIN_HEADER_SIZE as u8;
    normalized.extend_from_slice(&bytes[header_size..bytes.len() - CRC_SIZE]);
    let crc = super::checksum(&normalized);
    normalized.extend_from_slice(&crc.to_le_bytes());
    Ok(Cow::Owned(normalized))
}

impl<'a> FitStream<'a> {
    pub(super) fn new(bytes: &'a [u8]) -> Result<Self, FitDecodeError> {
        Ok(Self {
            bytes: validated_envelope(bytes)?,
            position: 0,
            processor: FitStreamProcessor::new(),
            base_timestamp: None,
            messages: 0,
            crc_seen: false,
        })
    }

    pub(super) fn next(&mut self) -> Result<Option<(FitObject, &[u8])>, FitDecodeError> {
        use FitDecodeError::*;
        let remaining = &self.bytes[self.position..];
        if remaining.is_empty() {
            return if self.crc_seen {
                Ok(None)
            } else {
                Err(InvalidEncoding)
            };
        }
        let (rest, object) = self
            .processor
            .deserialize_next(remaining)
            .map_err(|_| InvalidEncoding)?;
        if rest.len() >= remaining.len() {
            return Err(InvalidEncoding);
        }
        let wire = &remaining[..remaining.len() - rest.len()];
        self.position += wire.len();
        match &object {
            FitObject::Crc(_) => self.crc_seen = true,
            FitObject::DataMessage(_) => {
                self.messages += 1;
                if self.messages > MAX_MESSAGES {
                    return Err(LimitExceeded);
                }
            }
            _ => {}
        }
        Ok(Some((object, wire)))
    }

    pub(super) fn expand_timestamp(
        &mut self,
        message: &mut FitDataMessage,
    ) -> Result<(), FitDecodeError> {
        use FitDecodeError::InvalidCompressedTimestamp;
        if let Some(time) = timestamp(message, TIMESTAMP) {
            self.base_timestamp = Some(time);
        }
        if let Some(offset) = message.time_offset() {
            let base = self.base_timestamp.ok_or(InvalidCompressedTimestamp)?;
            let offset = u32::from(offset);
            let time = (base & !COMPRESSED_TIMESTAMP_MASK) + offset;
            let time = if offset < base & COMPRESSED_TIMESTAMP_MASK {
                time.checked_add(COMPRESSED_TIMESTAMP_PERIOD)
                    .ok_or(InvalidCompressedTimestamp)?
            } else {
                time
            };
            message.fields_mut().insert(TIMESTAMP, Value::UInt32(time));
            self.base_timestamp = Some(time);
        }
        Ok(())
    }
}

/// Decode exactly one CRC-validated FIT activity. No partial result on failure.
/// Unknown messages are skipped; packed components, developer measurements, GPS,
/// serial numbers and separate HR streams are not part of this activity view.
/// Record timestamps must increase strictly and remain within session elapsed
/// duration plus at most 60 seconds of terminal excess. Equal timestamps are not
/// merged or assigned invented subsecond offsets; terminal values never extend
/// the declared duration. Failures expose fixed codes through [`FitDecodeError::code`].
pub fn decode_activity(bytes: &[u8]) -> Result<DecodedActivity, FitDecodeError> {
    use FitDecodeError::*;
    let mut stream = FitStream::new(bytes)?;
    let mut session = None;
    let mut files = 0;
    let mut workout = None;
    let mut steps = Vec::new();
    let mut execution_ftp_watts = None;
    let mut rider_weight_kg = None;
    let mut records = Vec::new();
    let mut laps = Vec::new();
    let mut events = Vec::new();
    let mut devices = Vec::new();
    while let Some((object, _)) = stream.next()? {
        if let FitObject::DataMessage(mut message) = object {
            stream.expand_timestamp(&mut message)?;
            match message.global_message_number() {
                MSG_FILE_ID => {
                    files += 1;
                    if number(&message, FILE_ID_TYPE) != Some(f64::from(FILE_TYPE_ACTIVITY)) {
                        return Err(UnsupportedActivity);
                    }
                }
                MSG_USER_PROFILE => {
                    rider_weight_kg =
                        number(&message, USER_PROFILE_WEIGHT).map(|w| w / WEIGHT_SCALE);
                }
                MSG_ZONES_TARGET => {
                    execution_ftp_watts = number(&message, ZONES_TARGET_FTP);
                }
                MSG_WORKOUT => {
                    workout = Some(message);
                }
                MSG_WORKOUT_STEP => {
                    const MAX_WORKOUT_STEPS: usize = 10_000;
                    if steps.len() >= MAX_WORKOUT_STEPS {
                        return Err(LimitExceeded);
                    }
                    steps.push(message);
                }
                MSG_SESSION => {
                    if session.replace(message).is_some() {
                        return Err(UnsupportedActivity);
                    }
                }
                MSG_RECORD => {
                    if records.len() >= MAX_RECORDS {
                        return Err(LimitExceeded);
                    }
                    records.push(message);
                }
                MSG_LAP => laps.push(message),
                MSG_DEVICE_INFO => {
                    if devices.len() >= MAX_SENSORS {
                        return Err(LimitExceeded);
                    }
                    devices.push(message);
                }
                MSG_EVENT if number(&message, EVENT_EVENT) == Some(f64::from(EVENT_TIMER)) => {
                    events.push(message)
                }
                // Register developer field types so the binary parser can consume them.
                // Field-description messages have no date/time fields; no local timezone
                // conversion or general profile/component expansion is invoked.
                MSG_FIELD_DESCRIPTION => {
                    stream
                        .processor
                        .decode_message(message)
                        .map_err(|_| InvalidEncoding)?;
                }
                _ => {}
            }
        }
    }
    let session = session.ok_or(UnsupportedActivity)?;
    if files != 1 || records.is_empty() {
        return Err(UnsupportedActivity);
    }
    let sport = match number(&session, SESSION_SPORT) {
        Some(v) if v == f64::from(SPORT_CYCLING) => FitSport::Cycling,
        Some(SPORT_RUNNING) => FitSport::Running,
        Some(SPORT_GENERIC | SPORT_FITNESS_EQUIPMENT | SPORT_TRAINING | SPORT_HIIT) => {
            FitSport::Training
        }
        _ => return Err(UnsupportedActivity),
    };
    let start = timestamp(&session, SESSION_START_TIME).ok_or(MissingTimestamp)?;
    let summary = summary(&session, false);
    let duration = summary
        .elapsed_seconds
        .filter(|v| *v > 0.0)
        .ok_or(InvalidDuration)?;
    let elapsed = |time: u32| f64::from(time) - f64::from(start);
    let mut previous = -1.0;
    let records = records
        .iter()
        .map(|message| {
            let offset = elapsed(timestamp(message, TIMESTAMP).ok_or(MissingTimestamp)?);
            if offset < 0.0 || offset > duration + MAX_TERMINAL_TIMESTAMP_EXCESS_SECONDS {
                return Err(RecordOutsideSession);
            }
            if offset == previous {
                return Err(RepeatedRecordTimestamp);
            }
            if offset < previous {
                return Err(BackwardsRecordTimestamp);
            }
            previous = offset;
            let cadence = number(message, RECORD_CADENCE).and_then(|v| {
                let cycles = v + number(message, FRACTIONAL_CADENCE).unwrap_or(0.0)
                    / FRACTIONAL_CADENCE_SCALE;
                match sport {
                    FitSport::Cycling => Some(cycles),
                    FitSport::Running => Some(cycles * RUNNING_STEPS_PER_CYCLE),
                    FitSport::Training => None,
                }
            });
            Ok(DecodedRecord {
                elapsed_seconds: offset,
                power_watts: number(message, RECORD_POWER),
                heart_rate_bpm: number(message, RECORD_HEART_RATE),
                speed_meters_per_second: number(message, ENHANCED_SPEED)
                    .or_else(|| number(message, RECORD_SPEED))
                    .map(|v| v / SPEED_SCALE),
                cadence,
                distance_meters: number(message, RECORD_DISTANCE).map(|v| v / DISTANCE_SCALE),
                altitude_meters: number(message, ENHANCED_ALTITUDE)
                    .or_else(|| number(message, RECORD_ALTITUDE))
                    .map(|v| v / ALTITUDE_SCALE - ALTITUDE_OFFSET_METERS),
            })
        })
        .collect::<Result<Vec<_>, FitDecodeError>>()?;
    let laps = laps
        .iter()
        .enumerate()
        .map(|(index, message)| {
            let summary = self::summary(message, true);
            let start_seconds = timestamp(message, LAP_START_TIME).map(elapsed);
            let end_seconds = start_seconds
                .zip(summary.elapsed_seconds)
                .map(|(s, d)| s + d);
            DecodedLap {
                workout_step_index: super::instructions::index(message, LAP_WORKOUT_STEP_INDEX),
                number: index + 1,
                start_seconds,
                end_seconds,
                usable_window_bounds: start_seconds
                    .zip(end_seconds)
                    .is_some_and(|(s, e)| 0.0 <= s && s < e && e <= duration),
                summary,
            }
        })
        .collect();
    let mut timer_events = events
        .iter()
        .map(|message| {
            let offset = elapsed(timestamp(message, TIMESTAMP).ok_or(MissingTimestamp)?);
            if offset < 0.0 || offset > duration + MAX_TERMINAL_TIMESTAMP_EXCESS_SECONDS {
                return Err(TimerOutsideSession);
            }
            let state = match number(message, EVENT_EVENT_TYPE) {
                Some(0.0) => TimerState::Active,
                Some(1.0 | 4.0 | 8.0 | 9.0) => TimerState::Paused,
                _ => TimerState::Unknown,
            };
            Ok(TimerEvent {
                elapsed_seconds: offset,
                state,
            })
        })
        .collect::<Result<Vec<_>, FitDecodeError>>()?;
    // Stable order preserves multiple transitions at the same timestamp.
    timer_events.sort_by(|a, b| a.elapsed_seconds.total_cmp(&b.elapsed_seconds));
    Ok(DecodedActivity {
        instructions: super::instructions::decode(workout.as_ref(), &steps, sport),
        execution_ftp_watts: execution_ftp_watts
            .or_else(|| number(&session, SESSION_THRESHOLD_POWER)),
        rider_weight_kg,
        start_unix_seconds: i64::from(start) + crate::consts::FIT_EPOCH_OFFSET_S as i64,
        duration_seconds: duration,
        sport,
        summary,
        records,
        laps,
        timer_events,
        sensors: devices
            .iter()
            .map(|message| sensor(message, timestamp(message, TIMESTAMP).map(elapsed)))
            .collect(),
    })
}
