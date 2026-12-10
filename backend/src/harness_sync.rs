//! Complete-window Harness reads reconciled into the provider-owned schedule cache.
//!
//! Harness already supplies WorkoutSpec/1, so there is no conversion layer. Identity
//! is the Harness scheduled-workout ID; its revision is kept as the external revision.

use std::collections::HashSet;

use chrono::NaiveTime;
use rusqlite::Connection;
use tp_core::workout_spec::{WorkoutPrescription, WorkoutSpec};
use tp_integrations::harness::{ScheduledWorkout, ScheduledWorkoutState, PROVIDER_ID};

use crate::{
    app_error::AppError,
    commands::providers::{require_active, PlanSyncReport, ProviderCapability},
    database::{provider_connections, scheduled_workouts},
};

/// TrainerPro executes cycling only; other Harness sports are not plan items here.
const EXECUTABLE_SPORT: &str = "cycling";
const STORED_TIME_FORMAT: &str = "%H:%M:%S";

pub(crate) fn persist_window(
    conn: &mut Connection,
    connection_id: &str,
    start_date: &str,
    end_date: &str,
    workouts: &[ScheduledWorkout],
    synced_at_unix_ms: i64,
) -> Result<PlanSyncReport, AppError> {
    if !is_iso_date(start_date) || !is_iso_date(end_date) || start_date > end_date {
        return Err(AppError::new(
            "harness_date_range",
            "Invalid Harness schedule window.",
        ));
    }
    let connection = require_active(conn, connection_id, Some(ProviderCapability::Planning))?;
    if connection.provider != PROVIDER_ID {
        return Err(AppError::new(
            "harness_connection",
            "This connection is not a Harness account.",
        ));
    }
    let inconsistent = || {
        AppError::new(
            "harness_response",
            "Harness returned an inconsistent schedule window.",
        )
    };
    let mut report = PlanSyncReport {
        inserted: 0,
        updated: 0,
        unchanged: 0,
        removed: 0,
        unsupported: 0,
        issues: vec![],
        oldest_date_local: start_date.into(),
        newest_date_local: end_date.into(),
    };
    let mut seen = HashSet::new();
    // Every scheduled cycling workout stays present, including invalid ones, so a
    // bad revision keeps the last good cached copy instead of retiring it.
    let mut present = HashSet::new();
    let mut prepared = Vec::new();
    for workout in workouts {
        let data = &workout.data;
        if !is_iso_date(&data.date)
            || data.date.as_str() < start_date
            || data.date.as_str() > end_date
            || !seen.insert(workout.id.clone())
        {
            return Err(inconsistent());
        }
        if workout.state != ScheduledWorkoutState::Scheduled || data.sport != EXECUTABLE_SPORT {
            continue;
        }
        present.insert(workout.id.clone());
        match executable_definition(workout) {
            Ok(json) => prepared.push((workout, json)),
            Err(message) => {
                report.unsupported += 1;
                let name = data.title.as_deref().unwrap_or(&workout.id);
                report
                    .issues
                    .push(format!("{name} ({}): {message}", data.date));
            }
        }
    }
    let transaction = conn.transaction()?;
    for (workout, json) in prepared {
        let schedule_id = uuid::Uuid::new_v4().to_string();
        let definition_id = uuid::Uuid::new_v4().to_string();
        let revision = workout.revision.to_string();
        let local_time = workout
            .data
            .local_time
            .as_deref()
            .map(stored_time)
            .transpose()
            .map_err(|_| inconsistent())?;
        // Storage keeps a time and its zone together; all-day dates use the
        // account zone, then the machine's local zone.
        let time_zone = local_time.as_ref().map(|_| workout.data.timezone.as_str());
        match scheduled_workouts::upsert_synced(
            &transaction,
            &scheduled_workouts::SyncedScheduledWorkout {
                schedule_id_for_insert: &schedule_id,
                definition_id_for_insert: &definition_id,
                provider_connection_id: connection_id,
                external_event_id: &workout.id,
                external_event_id_i64: None,
                definition_origin: PROVIDER_ID,
                external_revision: Some(&revision),
                tpw_json: &json,
                scheduled_date_local: &workout.data.date,
                scheduled_time_local: local_time.as_deref(),
                scheduled_time_zone: time_zone,
                synced_at_unix_ms,
            },
        )? {
            scheduled_workouts::SyncedScheduleChange::Inserted => report.inserted += 1,
            scheduled_workouts::SyncedScheduleChange::Updated => report.updated += 1,
            scheduled_workouts::SyncedScheduleChange::Unchanged => report.unchanged += 1,
        }
    }
    report.removed = scheduled_workouts::remove_missing_in_window(
        &transaction,
        connection_id,
        start_date,
        end_date,
        &present,
        synced_at_unix_ms,
    )?;
    if report.issues.is_empty() {
        provider_connections::record_sync_success(&transaction, connection_id, synced_at_unix_ms)?;
    } else {
        provider_connections::record_sync_failure(
            &transaction,
            connection_id,
            &format!(
                "{} Harness workout(s) could not be synchronized. {}",
                report.issues.len(),
                report.issues[0]
            ),
            synced_at_unix_ms,
        )?;
    }
    transaction.commit()?;
    Ok(report)
}

fn executable_definition(workout: &ScheduledWorkout) -> Result<String, String> {
    let definition = workout
        .data
        .workout_definition
        .as_ref()
        .ok_or("Harness supplied no structured workout.")?;
    let spec =
        WorkoutSpec::from_json(&definition.to_string()).map_err(|error| error.to_string())?;
    if !matches!(spec.prescription, WorkoutPrescription::Cycling { .. }) {
        return Err("The structured workout is not a cycling prescription.".into());
    }
    spec.to_json_pretty().map_err(|error| error.to_string())
}

fn stored_time(value: &str) -> Result<String, chrono::ParseError> {
    NaiveTime::parse_from_str(value, "%H:%M:%S%.f")
        .or_else(|_| NaiveTime::parse_from_str(value, "%H:%M"))
        .map(|time| time.format(STORED_TIME_FORMAT).to_string())
}

fn is_iso_date(value: &str) -> bool {
    chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d").is_ok_and(|date| date.to_string() == value)
}

#[cfg(test)]
mod tests;
