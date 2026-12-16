//! Normal per-launch application tracing, including the frontend bridge.

use std::path::{Path, PathBuf};

use tracing_subscriber::prelude::*;

const FRONTEND_TRACE_MAX_BYTES: usize = 1_024;
const SESSION_LOG_FILE: &str = "trainerpro.log";
const PREVIOUS_SESSION_LOGS_KEPT: usize = 10;

/// Logs from earlier launches; 1 is the most recent.
fn previous_session_log(log_dir: &Path, launches_ago: usize) -> PathBuf {
    log_dir.join(format!("trainerpro.{launches_ago}.log"))
}

/// Shift each retained log one launch older, replacing the oldest.
fn rotate_session_logs(log_dir: &Path) -> std::io::Result<()> {
    for launches_ago in (1..=PREVIOUS_SESSION_LOGS_KEPT).rev() {
        let newer = match launches_ago {
            1 => log_dir.join(SESSION_LOG_FILE),
            _ => previous_session_log(log_dir, launches_ago - 1),
        };
        match std::fs::rename(newer, previous_session_log(log_dir, launches_ago)) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    Ok(())
}

pub fn init(log_dir: &Path) -> Result<(), Box<dyn std::error::Error>> {
    std::fs::create_dir_all(log_dir)?;
    // Losing history must not prevent the app from starting.
    let rotation = rotate_session_logs(log_dir);
    let log_file = std::fs::File::create(log_dir.join(SESSION_LOG_FILE))?;
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| "info,tp_ble=debug".into());
    tracing_subscriber::registry()
        .with(filter)
        .with(tracing_subscriber::fmt::layer().with_writer(std::io::stderr))
        .with(
            tracing_subscriber::fmt::layer()
                .with_ansi(false)
                .with_writer(std::sync::Mutex::new(log_file)),
        )
        .try_init()?;
    tracing::info!("event=backend_ready");
    if let Err(error) = rotation {
        tracing::warn!("could not keep previous session logs: {error}");
    }
    Ok(())
}

/// Frontend events use logfmt and deliberately omit transcripts, workout or
/// measurement data, device identity, and paths.
#[tauri::command]
pub fn trace_frontend(message: String) {
    if message.len() <= FRONTEND_TRACE_MAX_BYTES
        && !message.chars().any(|character| character.is_control())
    {
        tracing::info!(target: "trainerpro_frontend", "{message}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotation_keeps_a_bounded_history_newest_first() {
        let log_dir =
            std::env::temp_dir().join(format!("trainerpro-logs-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&log_dir).unwrap();
        let launches = PREVIOUS_SESSION_LOGS_KEPT + 2;
        for launch in 1..=launches {
            rotate_session_logs(&log_dir).unwrap();
            std::fs::write(log_dir.join(SESSION_LOG_FILE), launch.to_string()).unwrap();
        }

        let read = |path: PathBuf| std::fs::read_to_string(path).unwrap();
        assert_eq!(read(log_dir.join(SESSION_LOG_FILE)), launches.to_string());
        for launches_ago in 1..=PREVIOUS_SESSION_LOGS_KEPT {
            assert_eq!(
                read(previous_session_log(&log_dir, launches_ago)),
                (launches - launches_ago).to_string()
            );
        }
        assert!(!previous_session_log(&log_dir, PREVIOUS_SESSION_LOGS_KEPT + 1).exists());
        std::fs::remove_dir_all(log_dir).unwrap();
    }
}
