//! Managed application state plus profile and settings access.

use std::collections::HashMap;
use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::sync::Mutex;

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use tp_core::cadence_nag::{CadenceMargin, CadenceNagRule};

use crate::database as db;
use crate::device_hub::DeviceHub;
use crate::player_runtime::PlayerHandle;

pub struct AppState {
    pub db: Mutex<Connection>,
    pub data_dir: PathBuf,
    /// OS credential-vault service name, scoped by the active Tauri bundle id
    /// so production and QA credentials remain isolated.
    pub credential_service: String,
    /// Harness origin: production, or a developer override in debug/QA builds.
    pub harness_origin: String,
    /// Garmin service origins: production in the application, a stub in tests.
    pub garmin_endpoints: tp_integrations::garmin::GarminEndpoints,
    pub hub: DeviceHub,
    pub player: tokio::sync::Mutex<Option<PlayerHandle>>,
    /// whatsonzwift caches (per app run).
    pub woz_collections: Mutex<Option<Vec<crate::whatsonzwift_source::WozCollection>>>,
    pub woz_cache: Mutex<
        std::collections::HashMap<
            String,
            Vec<(
                tp_core::model::ExecutableWorkout,
                crate::whatsonzwift_source::WozWorkout,
            )>,
        >,
    >,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub ftp: u16,
    pub weight_kg: f64,
}

impl Default for Profile {
    fn default() -> Self {
        Profile {
            name: String::new(),
            ftp: 200,
            weight_kg: 75.0,
        }
    }
}

/// One workout-library provider's persisted state — the plugin surface. A
/// provider has a string id (`woz`, …), an `enabled` toggle, and a
/// stringly-typed `values` bag whose keys are declared per-provider by the
/// frontend descriptor (`frontend/sources.ts`). Adding a provider needs no schema
/// change here, just a new id + its fetch code. Reused by trainer-coach.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SourceConfig {
    pub enabled: bool,
    #[serde(default)]
    pub values: HashMap<String, String>,
}

impl SourceConfig {
    pub fn get(&self, key: &str) -> String {
        self.values.get(key).cloned().unwrap_or_default()
    }
}

/// Built-in provider defaults, so the Libraries list is always complete even
/// before anything is saved. `woz` is opt-in because it fetches from a
/// third-party site — the user enables it in Settings → Libraries.
fn default_sources() -> HashMap<String, SourceConfig> {
    let mut m = HashMap::new();
    m.insert(
        "woz".to_string(),
        SourceConfig {
            enabled: false,
            values: HashMap::new(),
        },
    );
    m
}

/// Resolve the providers map from persisted settings, starting from the
/// built-in defaults so every known provider is always present. Pure (no DB)
/// so the merge is testable.
fn load_sources(saved_sources: Option<&str>) -> HashMap<String, SourceConfig> {
    let mut sources = default_sources();
    if let Some(v) = saved_sources {
        if let Ok(m) = serde_json::from_str::<HashMap<String, SourceConfig>>(v) {
            sources.extend(m);
        }
    }
    sources
}

const MILLIS_PER_SECOND: u64 = 1_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CadenceLimitUnit {
    Rpm,
    Percent,
}

/// When and how the rider is nagged about cadence. The limits keep a value per
/// unit so switching units does not lose the other one. Ranges and choices are
/// mirrored by the inputs in `frontend/cadenceNag.ts`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CadenceNagSettings {
    pub enabled: bool,
    pub limit_unit: CadenceLimitUnit,
    pub below_target_rpm: u16,
    pub above_target_rpm: u16,
    pub below_target_pct: u16,
    pub above_target_pct: u16,
    pub first_nag_delay_s: u16,
    pub repeat_interval_s: u16,
    /// Nags before giving up until the rider recovers; `None` never gives up.
    pub max_nags: Option<u32>,
    pub shake_enabled: bool,
    pub pacer_enabled: bool,
    pub pacer_volume_pct: u16,
}

impl Default for CadenceNagSettings {
    fn default() -> Self {
        CadenceNagSettings {
            enabled: false,
            limit_unit: CadenceLimitUnit::Rpm,
            below_target_rpm: 7,
            above_target_rpm: 7,
            below_target_pct: 10,
            above_target_pct: 10,
            first_nag_delay_s: 3,
            repeat_interval_s: 8,
            max_nags: Some(3),
            shake_enabled: true,
            pacer_enabled: true,
            pacer_volume_pct: 60,
        }
    }
}

impl CadenceNagSettings {
    const MARGIN_RANGE: RangeInclusive<u16> = 3..=25;
    const FIRST_NAG_DELAY_S_RANGE: RangeInclusive<u16> = 1..=10;
    /// The minimum outlasts the pacer (`PACER_DURATION_S` in
    /// `frontend/sounds.ts`), so one nag never ticks over the next.
    const REPEAT_INTERVAL_S_RANGE: RangeInclusive<u16> = 5..=30;
    const PACER_VOLUME_PCT_RANGE: RangeInclusive<u16> = 5..=100;
    const MAX_NAGS_CHOICES: [u32; 3] = [1, 3, 5];

    /// Every value brought inside its supported range.
    fn clamped(self) -> Self {
        let within =
            |value: u16, range: RangeInclusive<u16>| value.clamp(*range.start(), *range.end());
        let [.., most_nags] = Self::MAX_NAGS_CHOICES;
        Self {
            below_target_rpm: within(self.below_target_rpm, Self::MARGIN_RANGE),
            above_target_rpm: within(self.above_target_rpm, Self::MARGIN_RANGE),
            below_target_pct: within(self.below_target_pct, Self::MARGIN_RANGE),
            above_target_pct: within(self.above_target_pct, Self::MARGIN_RANGE),
            first_nag_delay_s: within(self.first_nag_delay_s, Self::FIRST_NAG_DELAY_S_RANGE),
            repeat_interval_s: within(self.repeat_interval_s, Self::REPEAT_INTERVAL_S_RANGE),
            max_nags: self.max_nags.map(|max_nags| {
                Self::MAX_NAGS_CHOICES
                    .into_iter()
                    .find(|choice| *choice >= max_nags)
                    .unwrap_or(most_nags)
            }),
            pacer_volume_pct: within(self.pacer_volume_pct, Self::PACER_VOLUME_PCT_RANGE),
            ..self
        }
    }

    /// The rule to ride by; `None` while the nagger is off.
    pub fn rule(&self) -> Option<CadenceNagRule> {
        let (below_target, above_target) = match self.limit_unit {
            CadenceLimitUnit::Rpm => (
                CadenceMargin::Rpm(self.below_target_rpm.into()),
                CadenceMargin::Rpm(self.above_target_rpm.into()),
            ),
            CadenceLimitUnit::Percent => (
                CadenceMargin::PercentOfTarget(self.below_target_pct.into()),
                CadenceMargin::PercentOfTarget(self.above_target_pct.into()),
            ),
        };
        self.enabled.then(|| CadenceNagRule {
            below_target,
            above_target,
            first_nag_delay_ms: u64::from(self.first_nag_delay_s) * MILLIS_PER_SECOND,
            repeat_interval_ms: u64::from(self.repeat_interval_s) * MILLIS_PER_SECOND,
            max_nags: self.max_nags,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    pub profile: Profile,
    pub record_distance: bool,
    pub intensity_default: f64,
    /// Extra folder FIT files are copied to at ride end (friendly names).
    /// None = app data dir only.
    #[serde(default)]
    pub export_dir: Option<String>,
    /// Workout-library providers, keyed by id (see `SourceConfig`).
    pub sources: HashMap<String, SourceConfig>,
    pub cadence_nag: CadenceNagSettings,
}

impl Settings {
    /// A provider's config by id (default = disabled, empty).
    pub fn source(&self, id: &str) -> SourceConfig {
        self.sources.get(id).cloned().unwrap_or_default()
    }
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            profile: Profile::default(),
            record_distance: true,
            intensity_default: 1.0,
            export_dir: None,
            sources: default_sources(),
            cadence_nag: CadenceNagSettings::default(),
        }
    }
}

impl AppState {
    pub fn settings(&self) -> Settings {
        let conn = self.db.lock().unwrap();
        load_settings(&conn)
    }

    pub fn save_settings(&self, s: &Settings) -> Result<(), rusqlite::Error> {
        let conn = self.db.lock().unwrap();
        save_settings(&conn, s)
    }

    pub fn activities_dir(&self) -> PathBuf {
        self.data_dir.join("activities")
    }
}

/// Saved nagger choices, or the defaults (off) when missing or unreadable.
/// Clamping here covers every reader, whatever was stored.
fn load_cadence_nag(saved: Option<&str>) -> CadenceNagSettings {
    saved
        .and_then(|json| serde_json::from_str::<CadenceNagSettings>(json).ok())
        .unwrap_or_default()
        .clamped()
}

fn load_settings(conn: &Connection) -> Settings {
    let mut s = Settings::default();
    let get = |key| db::settings::get(conn, key).ok().flatten();
    if let Some(v) = get("profile") {
        if let Ok(p) = serde_json::from_str(&v) {
            s.profile = p;
        }
    }
    if let Some(v) = get("record_distance") {
        s.record_distance = v == "true";
    }
    if let Some(v) = get("intensity_default") {
        if let Ok(i) = v.parse() {
            s.intensity_default = i;
        }
    }
    if let Some(v) = get("export_dir") {
        if !v.is_empty() {
            s.export_dir = Some(v);
        }
    }
    s.sources = load_sources(get("sources").as_deref());
    s.cadence_nag = load_cadence_nag(get("cadence_nag").as_deref());
    s
}

fn save_settings(conn: &Connection, s: &Settings) -> Result<(), rusqlite::Error> {
    db::settings::set(conn, "profile", &serde_json::to_string(&s.profile).unwrap())?;
    db::settings::set(
        conn,
        "record_distance",
        if s.record_distance { "true" } else { "false" },
    )?;
    db::settings::set(conn, "intensity_default", &s.intensity_default.to_string())?;
    db::settings::set(conn, "export_dir", s.export_dir.as_deref().unwrap_or(""))?;
    db::settings::set(conn, "sources", &serde_json::to_string(&s.sources).unwrap())?;
    db::settings::set(
        conn,
        "cadence_nag",
        &serde_json::to_string(&s.cadence_nag).unwrap(),
    )?;
    Ok(())
}

pub fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings_connection() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);")
            .unwrap();
        conn
    }

    #[test]
    fn distance_defaults_enabled_and_preserves_saved_choices() {
        let conn = settings_connection();
        assert!(load_settings(&conn).record_distance);
        for enabled in [false, true] {
            let mut settings = load_settings(&conn);
            settings.record_distance = enabled;
            save_settings(&conn, &settings).unwrap();
            assert_eq!(load_settings(&conn).record_distance, enabled);
        }
    }

    #[test]
    fn settings_update_requires_sources() {
        let mut payload = serde_json::to_value(Settings::default()).unwrap();
        payload.as_object_mut().unwrap().remove("sources");
        assert!(serde_json::from_value::<Settings>(payload).is_err());
    }

    #[test]
    fn fresh_install_gets_default_providers() {
        let s = load_sources(None);
        assert!(!s["woz"].enabled, "Zwift off until enabled");
    }

    #[test]
    fn saved_sources_win_over_defaults() {
        let saved = r#"{"woz":{"enabled":true,"values":{}}}"#;
        let s = load_sources(Some(saved));
        assert!(s["woz"].enabled, "explicit enable respected");
    }
}
