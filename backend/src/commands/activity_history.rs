//! Activity-history, FIT and ride-image export IPC commands.

use std::fs::File;
use std::io::BufReader;

use base64::Engine as _;
use serde::Serialize;
use tauri::{AppHandle, Runtime, State};
use tauri_plugin_opener::OpenerExt;
use tp_core::journal::{compute_activity_segments, replay, SessionRecording};
use tp_core::metrics::session_totals;

use crate::app_error::AppError;
use crate::app_state::AppState;
use crate::database::activities as activity_db;

type R<T> = Result<T, AppError>;

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const MILLIS_PER_SECOND: f64 = 1000.0;

#[derive(Debug, Clone, Serialize)]
pub struct ActivityRow {
    pub id: String,
    pub scheduled_workout_id: Option<String>,
    pub workout_name: String,
    pub started_at_unix_ms: i64,
    pub timer_s: u32,
    pub average_power_w: Option<u16>,
    pub normalized_power_w: Option<u16>,
    pub training_stress_score: Option<f64>,
    pub average_heart_rate_bpm: Option<u16>,
    pub completed_pct: f64,
    pub fit_path: String,
}

#[tauri::command]
pub async fn list_activities(state: State<'_, AppState>) -> R<Vec<ActivityRow>> {
    let conn = state.db.lock().unwrap();
    Ok(activity_db::list(&conn)?
        .into_iter()
        .map(ActivityRow::from)
        .collect())
}

impl From<activity_db::ActivityListRow> for ActivityRow {
    fn from(row: activity_db::ActivityListRow) -> Self {
        ActivityRow {
            id: row.id,
            scheduled_workout_id: row.scheduled_workout_id,
            workout_name: row.workout_name,
            started_at_unix_ms: row.started_at_unix_ms,
            timer_s: row.timer_s,
            average_power_w: row.average_power_w,
            normalized_power_w: row.normalized_power_w,
            training_stress_score: row.training_stress_score,
            average_heart_rate_bpm: row.average_heart_rate_bpm,
            completed_pct: row.completed_pct,
            fit_path: row.fit_path,
        }
    }
}

/// Deletes an activity from history: the SQLite row plus the app's own .fit and
/// journal files. Any copy you exported elsewhere (export folder, Save
/// As…) is left alone.
#[tauri::command]
pub async fn delete_activity(
    state: State<'_, AppState>,
    operations: State<'_, super::providers::ActivityTransfers>,
    id: String,
) -> R<()> {
    let _operation = operations.acquire()?;
    let paths = {
        let conn = state.db.lock().unwrap();
        activity_db::delete(&conn, &id)?
    };
    if let Some(paths) = paths {
        let _ = std::fs::remove_file(paths.fit_path);
        let _ = std::fs::remove_file(paths.journal_path);
    }
    Ok(())
}

#[tauri::command]
pub async fn save_fit_as(state: State<'_, AppState>, id: String, dest_path: String) -> R<()> {
    let fit: String = {
        let conn = state.db.lock().unwrap();
        activity_db::fit_path(&conn, &id)?
            .ok_or_else(|| AppError::new("not_found", "activity not found"))?
    };
    std::fs::copy(fit, dest_path)?;
    Ok(())
}

#[tauri::command]
pub async fn reveal_fit<Rt: Runtime>(
    app: AppHandle<Rt>,
    state: State<'_, AppState>,
    id: String,
) -> R<()> {
    let fit: String = {
        let conn = state.db.lock().unwrap();
        activity_db::fit_path(&conn, &id)?
            .ok_or_else(|| AppError::new("not_found", "activity not found"))?
    };
    app.opener()
        .reveal_item_in_dir(&fit)
        .map_err(|e| AppError::new("io", e.to_string()))
}

/// What was ridden, on the ride's own clock: pauses take no time, and skipped
/// workout segments are absent.
#[derive(Debug, Clone, Serialize)]
pub struct ActivityRecording {
    /// FTP the ride was executed against.
    pub ftp_w: u16,
    pub average_cadence_rpm: Option<u16>,
    pub segments: Vec<RecordedSegment>,
    pub samples: Vec<RecordedSample>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RecordedSegment {
    pub timer_start_s: f64,
    pub timer_duration_s: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct RecordedSample {
    pub timer_s: f64,
    pub power_w: Option<u16>,
    /// Prescribed power. Absent where nothing was prescribed.
    pub target_power_w: Option<u16>,
    pub heart_rate_bpm: Option<u16>,
}

fn ms_to_s(ms: u64) -> f64 {
    ms as f64 / MILLIS_PER_SECOND
}

impl From<&SessionRecording> for ActivityRecording {
    fn from(data: &SessionRecording) -> Self {
        let segments = compute_activity_segments(data)
            .iter()
            .map(|segment| RecordedSegment {
                timer_start_s: ms_to_s(data.timer_ms_at(segment.start_ms)),
                timer_duration_s: ms_to_s(segment.timer_ms),
            })
            .collect();
        ActivityRecording {
            ftp_w: data.header.ftp_w,
            average_cadence_rpm: session_totals(data, data.header.ftp_w).average_cadence_rpm,
            segments,
            samples: data
                .samples
                .iter()
                .map(|s| RecordedSample {
                    timer_s: ms_to_s(data.timer_ms_at(s.t_ms)),
                    power_w: s.power_w,
                    target_power_w: s.target_power_w,
                    heart_rate_bpm: s.heart_rate_bpm,
                })
                .collect(),
        }
    }
}

#[tauri::command]
pub async fn get_activity_recording(
    state: State<'_, AppState>,
    id: String,
) -> R<ActivityRecording> {
    let journal_path = {
        let conn = state.db.lock().unwrap();
        activity_db::artifacts(&conn, &id)?
            .ok_or_else(|| AppError::new("not_found", "activity not found"))?
            .journal_path
    };
    let data = replay(BufReader::new(File::open(journal_path)?))?;
    Ok(ActivityRecording::from(&data))
}

/// Writes the ride image the frontend drew. Anything but a PNG is refused.
#[tauri::command]
pub async fn save_ride_image(dest_path: String, png_base64: String) -> R<()> {
    let png = base64::engine::general_purpose::STANDARD
        .decode(png_base64)
        .map_err(|e| AppError::new("invalid_image", e.to_string()))?;
    if !png.starts_with(PNG_SIGNATURE) {
        return Err(AppError::new("invalid_image", "ride image is not a PNG"));
    }
    std::fs::write(dest_path, png)?;
    Ok(())
}
