//! Next Up read model: scheduled workouts followed by local recommendations.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use serde::Serialize;
use tauri::State;

use crate::app_error::AppError;
use crate::app_state::AppState;
use crate::commands::workout::{self, WorkoutSummary};
use crate::database::{provider_connections, scheduled_workouts, workout_definitions};
use crate::local_date;

const LOCAL_FAVORITES_RECOMMENDER: &str = "local_favorites";
const LOCAL_FAVORITES_LOOKBACK_DAYS: i64 = 180;
const MILLISECONDS_PER_DAY: i64 = 86_400_000;
const RECOMMENDATION_LIMIT: usize = 3;
// Every local calendar date is at most one day behind UTC. Fetch a broad
// candidate window, then apply each schedule's effective-zone cutoff.
const TIME_ZONE_DATE_MARGIN_DAYS: i64 = 1;
const STRUCTURED_RIDE_TRAINING_FOCUS: &str = "Structured Ride";

#[derive(Debug, Clone, Serialize)]
pub struct SchedulePlacement {
    pub date_local: String,
    pub time_local: Option<String>,
    pub time_zone: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NextUpItem {
    Scheduled {
        scheduled_workout_id: String,
        placement: SchedulePlacement,
        workout: WorkoutSummary,
    },
    Recommendation {
        recommender: String,
        training_focus: String,
        workout: WorkoutSummary,
    },
}

pub fn list(state: &State<'_, AppState>) -> Result<Vec<NextUpItem>, AppError> {
    list_at(state, Utc::now())
}

fn list_at(
    state: &State<'_, AppState>,
    now_utc: DateTime<Utc>,
) -> Result<Vec<NextUpItem>, AppError> {
    let ftp_w = state.settings().profile.ftp;
    let favorite_cutoff_unix_ms = now_utc
        .timestamp_millis()
        .saturating_sub(LOCAL_FAVORITES_LOOKBACK_DAYS * MILLISECONDS_PER_DAY);
    let (scheduled, favorites) = {
        let conn = state.db.lock().unwrap();
        (
            scheduled_at(&conn, now_utc)?,
            workout_definitions::list_by_activity_frequency_since(&conn, favorite_cutoff_unix_ms)?,
        )
    };
    assemble(scheduled, favorites, ftp_w)
}

fn scheduled_at(
    conn: &rusqlite::Connection,
    now_utc: DateTime<Utc>,
) -> Result<Vec<scheduled_workouts::ScheduledWorkoutWithDefinitionRow>, AppError> {
    let earliest = local_date::shift(
        &now_utc.date_naive().to_string(),
        -TIME_ZONE_DATE_MARGIN_DAYS,
    )
    .ok_or_else(|| AppError::new("next_up_date", "Could not calculate the schedule window."))?;
    let candidates = scheduled_workouts::list_for_next_up(conn, &earliest)?;
    // With Harness connected, its workouts arrive directly; the Garmin calendar
    // copies Harness delivered would show every session twice.
    let harness_connected =
        provider_connections::get_active_by_provider(conn, tp_integrations::harness::PROVIDER_ID)?
            .is_some();
    let mut connections = HashMap::new();
    let mut scheduled = Vec::new();
    for mut row in candidates {
        let mut provider = None;
        if let Some(connection_id) = &row.schedule.provider_connection_id {
            if !connections.contains_key(connection_id) {
                let connection = provider_connections::get(conn, connection_id)?;
                connections.insert(
                    connection_id.clone(),
                    connection.map(|row| (row.provider, row.time_zone)),
                );
            }
            let (connection_provider, account_zone) =
                connections[connection_id].clone().unwrap_or_default();
            provider = Some(connection_provider);
            if row.schedule.scheduled_time_zone.is_none() {
                // This read projection supplies the effective zone to the UI,
                // including all-day dates, without changing stored placement.
                row.schedule.scheduled_time_zone = account_zone;
            }
        }
        if harness_connected
            && provider.as_deref() == Some(tp_integrations::garmin::PROVIDER_ID)
            && is_harness_delivery(&row.definition.tpw_json)
        {
            continue;
        }
        // Next Up answers what to ride now: past dates leave it, missed or not.
        let today = local_date::today_at(now_utc, row.schedule.scheduled_time_zone.as_deref());
        if row.schedule.scheduled_date_local >= today {
            scheduled.push(row);
        }
    }
    Ok(scheduled)
}

fn is_harness_delivery(tpw_json: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(tpw_json)
        .ok()
        .and_then(|spec| spec["description"].as_str().map(str::to_owned))
        .is_some_and(|description| {
            description
                .lines()
                .any(|line| line.starts_with(tp_integrations::harness::GARMIN_DELIVERY_MARKER))
        })
}

fn assemble(
    scheduled: Vec<scheduled_workouts::ScheduledWorkoutWithDefinitionRow>,
    favorites: Vec<workout_definitions::WorkoutDefinitionRow>,
    ftp_w: u16,
) -> Result<Vec<NextUpItem>, AppError> {
    let scheduled_definition_ids = scheduled
        .iter()
        .map(|row| row.schedule.workout_definition_id.clone())
        .collect::<HashSet<_>>();
    let mut items = Vec::with_capacity(scheduled.len() + RECOMMENDATION_LIMIT);

    for row in scheduled {
        let workout = workout::summary_from_row(row.definition, ftp_w)?;
        items.push(NextUpItem::Scheduled {
            scheduled_workout_id: row.schedule.id,
            placement: SchedulePlacement {
                date_local: row.schedule.scheduled_date_local,
                time_local: row.schedule.scheduled_time_local,
                time_zone: row.schedule.scheduled_time_zone,
            },
            workout,
        });
    }

    for row in favorites
        .into_iter()
        .filter(|row| !scheduled_definition_ids.contains(&row.id))
        .take(RECOMMENDATION_LIMIT)
    {
        let workout = workout::summary_from_row(row, ftp_w)?;
        let training_focus = workout
            .training_focus
            .clone()
            .unwrap_or_else(|| STRUCTURED_RIDE_TRAINING_FOCUS.into());
        items.push(NextUpItem::Recommendation {
            recommender: LOCAL_FAVORITES_RECOMMENDER.into(),
            training_focus,
            workout,
        });
    }

    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TAGGED_TPW_JSON: &str = r#"{"format":"TPW","version":1,"title":"Tagged","training_focus":"Endurance Base","prescription":{"sport":"cycling","steps":[{"type":"steady","duration_seconds":3600,"power":{"type":"percent_ftp","percent":70}}]}}"#;
    const UNTAGGED_TPW_JSON: &str = r#"{"format":"TPW","version":1,"title":"Untagged","prescription":{"sport":"cycling","steps":[{"type":"steady","duration_seconds":3600,"power":{"type":"percent_ftp","percent":70}}]}}"#;

    fn definition(id: &str, tpw_json: &str) -> workout_definitions::WorkoutDefinitionRow {
        workout_definitions::WorkoutDefinitionRow {
            id: id.into(),
            tpw_json: tpw_json.into(),
            origin: None,
        }
    }

    #[test]
    fn schedule_cutoffs_and_labels_use_each_placements_effective_zone() {
        use chrono::TimeZone;
        let conn = crate::database::test_connection();
        conn.execute_batch("INSERT INTO provider_connections(id, provider, external_account_id, time_zone, created_at_unix_ms, updated_at_unix_ms)
            VALUES ('east','east-source','1','Europe/Zurich',1,1), ('west','west-source','2','America/New_York',1,1);
            INSERT INTO workout_definitions(id,tpw_json,created_at,updated_at) VALUES ('definition','{}',1,1);
            INSERT INTO scheduled_workouts(id,workout_definition_id,scheduled_date_local,provider_connection_id,external_event_id,created_at_unix_ms,updated_at_unix_ms)
            VALUES ('east-day','definition','2026-09-20','east','1',1,1), ('west-day','definition','2026-09-20','west','1',1,1);
            INSERT INTO scheduled_workouts(id,workout_definition_id,scheduled_date_local,scheduled_time_local,scheduled_time_zone,provider_connection_id,external_event_id,created_at_unix_ms,updated_at_unix_ms)
            VALUES ('explicit-west','definition','2026-09-20','07:00:00','America/New_York','east','2',1,1);").unwrap();
        let now = Utc.with_ymd_and_hms(2026, 9, 20, 22, 30, 0).unwrap();
        let rows = scheduled_at(&conn, now).unwrap();
        assert_eq!(
            rows.iter()
                .map(|row| row.schedule.id.as_str())
                .collect::<Vec<_>>(),
            ["west-day", "explicit-west"]
        );
        assert!(rows
            .iter()
            .all(|row| row.schedule.scheduled_time_zone.as_deref() == Some("America/New_York")));
        // Effective-zone projection does not mutate the original all-day placement.
        assert!(scheduled_workouts::get(&conn, "west-day")
            .unwrap()
            .unwrap()
            .scheduled_time_zone
            .is_none());
        let local_cutoff = local_date::today_at(now, None);
        conn.execute("INSERT INTO scheduled_workouts(id,workout_definition_id,scheduled_date_local,created_at_unix_ms,updated_at_unix_ms) VALUES ('local','definition',?1,1,1)", [&local_cutoff]).unwrap();
        let rows = scheduled_at(&conn, now).unwrap();
        let local = rows.iter().find(|row| row.schedule.id == "local").unwrap();
        assert!(local.schedule.scheduled_time_zone.is_none());
    }

    #[test]
    fn scheduled_items_precede_recommendations_and_suppress_duplicates() {
        let scheduled = vec![scheduled_workouts::ScheduledWorkoutWithDefinitionRow {
            schedule: scheduled_workouts::ScheduledWorkoutRow {
                id: "scheduled-1".into(),
                workout_definition_id: "tagged".into(),
                scheduled_date_local: "2026-09-15".into(),
                scheduled_time_local: Some("07:00:00".into()),
                scheduled_time_zone: Some("Europe/Zurich".into()),
                removed_at_unix_ms: None,
                provider_connection_id: None,
                external_event_id: None,
                external_revision: None,
                last_synced_at_unix_ms: None,
            },
            definition: definition("tagged", TAGGED_TPW_JSON),
        }];
        let favorites = vec![
            definition("tagged", TAGGED_TPW_JSON),
            definition("untagged", UNTAGGED_TPW_JSON),
        ];

        let items = assemble(scheduled, favorites, 250).unwrap();
        assert_eq!(items.len(), 2);
        match &items[0] {
            NextUpItem::Scheduled {
                scheduled_workout_id,
                placement,
                workout,
            } => {
                assert_eq!(scheduled_workout_id, "scheduled-1");
                assert_eq!(placement.time_local.as_deref(), Some("07:00:00"));
                assert_eq!(workout.id, "tagged");
            }
            other => panic!("expected scheduled item, got {other:?}"),
        }
        match &items[1] {
            NextUpItem::Recommendation {
                recommender,
                training_focus,
                workout,
            } => {
                assert_eq!(recommender, LOCAL_FAVORITES_RECOMMENDER);
                assert_eq!(training_focus, STRUCTURED_RIDE_TRAINING_FOCUS);
                assert_eq!(workout.id, "untagged");
            }
            other => panic!("expected recommendation, got {other:?}"),
        }
    }

    #[test]
    fn past_schedules_leave_next_up_and_today_stays() {
        use chrono::TimeZone;
        let conn = crate::database::test_connection();
        conn.execute_batch("INSERT INTO workout_definitions(id,tpw_json,created_at,updated_at) VALUES ('definition','{}',1,1);
            INSERT INTO scheduled_workouts(id,workout_definition_id,scheduled_date_local,created_at_unix_ms,updated_at_unix_ms)
            VALUES ('yesterday','definition','2026-09-19',1,1), ('today','definition','2026-09-20',1,1), ('tomorrow','definition','2026-09-21',1,1);").unwrap();
        let now = chrono::Local
            .with_ymd_and_hms(2026, 9, 20, 12, 0, 0)
            .unwrap()
            .with_timezone(&Utc);
        let rows = scheduled_at(&conn, now).unwrap();
        assert_eq!(
            rows.iter()
                .map(|row| row.schedule.id.as_str())
                .collect::<Vec<_>>(),
            ["today", "tomorrow"]
        );
    }

    #[test]
    fn garmin_copies_of_harness_workouts_hide_only_while_harness_is_connected() {
        use chrono::TimeZone;
        let delivered = r#"{"format":"WorkoutSpec","version":1,"title":"Z4","description":"Same warm-up.\nHarness delivery 7f0c1a2b-0000-4000-8000-000000000001","prescription":{"sport":"cycling","steps":[{"type":"steady","duration_seconds":600,"power":{"type":"percent_ftp","percent":70}}]}}"#;
        let conn = crate::database::test_connection();
        conn.execute_batch("INSERT INTO provider_connections(id, provider, external_account_id, created_at_unix_ms, updated_at_unix_ms)
            VALUES ('garmin','garmin','1',1,1), ('harness','harness','athlete',1,1);").unwrap();
        for (id, json) in [("delivered", delivered), ("own", TAGGED_TPW_JSON)] {
            conn.execute("INSERT INTO workout_definitions(id,tpw_json,created_at,updated_at) VALUES (?1,?2,1,1)", [id, json]).unwrap();
        }
        conn.execute_batch("INSERT INTO scheduled_workouts(id,workout_definition_id,scheduled_date_local,provider_connection_id,external_event_id,created_at_unix_ms,updated_at_unix_ms)
            VALUES ('garmin-copy','delivered','2026-09-21','garmin','1',1,1),
                   ('garmin-own','own','2026-09-21','garmin','2',1,1),
                   ('harness-original','delivered','2026-09-21','harness','h1',1,1);").unwrap();
        let now = Utc.with_ymd_and_hms(2026, 9, 20, 12, 0, 0).unwrap();
        let ids = |conn: &rusqlite::Connection| {
            scheduled_at(conn, now)
                .unwrap()
                .into_iter()
                .map(|row| row.schedule.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&conn), ["garmin-own", "harness-original"]);
        provider_connections::mark_disconnected(&conn, "harness", 2).unwrap();
        conn.execute("UPDATE scheduled_workouts SET removed_at_unix_ms = 2 WHERE provider_connection_id = 'harness'", []).unwrap();
        assert_eq!(ids(&conn), ["garmin-copy", "garmin-own"]);
    }
}
