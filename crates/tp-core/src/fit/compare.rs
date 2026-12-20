//! Directional comparison of an exported activity against a retained recording.
use super::{
    decode::{FitStream, TIMESTAMP},
    decode_activity,
    profile::*,
    FitDecodeError,
};
use fitparser::{
    de::{FitDataMessage, FitObject},
    profile::field_types::FitBaseType,
    Value,
};

/// True when the saved activity already contains all the incoming FIT evidence.
/// Compare ordered messages including unprojected fields such as GPS, allowing
/// different definitions, header versions, string padding and timestamp encoding.
/// The incoming export may omit a complete set of embedded workout instructions
/// and the redundant misnumbered FTP field from older TrainerPro recordings.
/// An error or a mismatch never establishes equivalence or activity identity.
pub fn equivalent_recording(saved: &[u8], incoming: &[u8]) -> Result<bool, FitDecodeError> {
    let mut original = FitStream::new(saved)?;
    let mut export = FitStream::new(incoming)?;
    let mut next = next_message(&mut export)?;
    let mut workout_seen = false;
    let mut omitted_workout = false;
    let mut trainerpro_file = false;
    let mut trainerpro_creator = false;
    let mut zone_ftp = None;

    while let Some(mut message) = next_message(&mut original)? {
        let fields = message.fields();
        let kind = message.global_message_number();
        match kind {
            MSG_WORKOUT => {
                if workout_seen {
                    return Ok(false);
                }
                workout_seen = true;
                omitted_workout =
                    next.as_ref().map(FitDataMessage::global_message_number) != Some(MSG_WORKOUT);
                if omitted_workout {
                    continue;
                }
            }
            MSG_WORKOUT_STEP if !workout_seen => return Ok(false),
            MSG_WORKOUT_STEP if omitted_workout => continue,
            MSG_FILE_ID => {
                trainerpro_file = fields.get(&FILE_ID_MANUFACTURER)
                    == Some(&Value::UInt16(MANUFACTURER_DEVELOPMENT))
                    && fields.get(&FILE_ID_PRODUCT) == Some(&Value::UInt16(PRODUCT_TRAINERPRO));
            }
            MSG_DEVICE_INFO
                if fields.get(&DEVICE_INFO_DEVICE_INDEX)
                    == Some(&Value::UInt8(DEVICE_INDEX_CREATOR)) =>
            {
                trainerpro_creator = matches!(fields.get(&DEVICE_INFO_PRODUCT_NAME), Some(Value::String(name)) if name == "TrainerPro");
            }
            MSG_ZONES_TARGET => {
                zone_ftp = match fields.get(&ZONES_TARGET_FUNCTIONAL_THRESHOLD_POWER) {
                    Some(Value::UInt16(watts)) if *watts > 0 => Some(*watts),
                    _ => None,
                };
            }
            _ => {}
        }
        let Some(other) = next else {
            return Ok(false);
        };
        if kind != other.global_message_number() {
            return Ok(false);
        }
        // Old TrainerPro duplicated zones_target FTP as uint16 in session 101.
        // A standard uint8 left-torque measurement must still match exactly.
        const OLD_TRAINERPRO_FTP: u8 = 101;
        if kind == MSG_SESSION
            && trainerpro_file
            && trainerpro_creator
            && !fields.contains_key(&SESSION_THRESHOLD_POWER)
            && !other.fields().contains_key(&OLD_TRAINERPRO_FTP)
            && zone_ftp
                .is_some_and(|watts| fields.get(&OLD_TRAINERPRO_FTP) == Some(&Value::UInt16(watts)))
        {
            message.fields_mut().remove(&OLD_TRAINERPRO_FTP);
        }
        if message.fields() != other.fields() {
            return Ok(false);
        }
        next = next_message(&mut export)?;
    }

    if next.is_some() {
        return Ok(false);
    }
    // One full activity validation suffices: all activity messages match and
    // only the saved file can carry extra instructions. Do not retain two sets
    // of decoded records, or infer a workout from orphaned step indices.
    let activity = decode_activity(saved)?;
    Ok(!workout_seen
        || activity.instructions.is_some_and(|w| {
            !w.steps.is_empty()
                && super::instructions::complete_steps(w.declared_step_count, &w.steps)
        }))
}

fn next_message(stream: &mut FitStream<'_>) -> Result<Option<FitDataMessage>, FitDecodeError> {
    while let Some((object, wire)) = stream.next()? {
        match object {
            FitObject::DataMessage(mut message) => {
                // Expansion would overwrite a populated timestamp and mask a conflict.
                if message.time_offset().is_some() && message.fields().contains_key(&TIMESTAMP) {
                    return Err(FitDecodeError::InvalidCompressedTimestamp);
                }
                stream.expand_timestamp(&mut message)?;
                return Ok(Some(message));
            }
            FitObject::DefinitionMessage(definition) => {
                // The raw field map drops duplicate field numbers. fitparser
                // 0.11 keeps definition numbers private, so inspect only the
                // field entries after the fixed definition header. Unknown base
                // types would otherwise be silently interpreted as uint8.
                if !definition.developer_field_definitions().is_empty() {
                    return Err(FitDecodeError::UnsupportedActivity);
                }
                const DEFINITION_HEADER_SIZE: usize = 6;
                const FIELD_DEFINITION_SIZE: usize = 3;
                let mut seen = [false; u8::MAX as usize + 1];
                for &[id, width, base] in wire[DEFINITION_HEADER_SIZE..]
                    .as_chunks::<FIELD_DEFINITION_SIZE>()
                    .0
                {
                    if width == 0
                        || !FitBaseType::is_named_variant(i64::from(base))
                        || std::mem::replace(&mut seen[usize::from(id)], true)
                    {
                        return Err(FitDecodeError::InvalidEncoding);
                    }
                }
            }
            _ => {}
        }
    }
    Ok(None)
}
