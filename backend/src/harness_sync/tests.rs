use super::*;
use crate::database::{provider_connections::ConnectedProvider, workout_definitions};
use serde_json::json;

const WINDOW_START: &str = "2030-01-01";
const WINDOW_END: &str = "2030-01-04";
const THRESHOLD_ID: &str = "6f1c1f43-6c55-4f0e-9a43-1c7a2a4c1a01";
const RUN_ID: &str = "6f1c1f43-6c55-4f0e-9a43-1c7a2a4c1a02";
const STRENGTH_ID: &str = "6f1c1f43-6c55-4f0e-9a43-1c7a2a4c1a03";
const ENDURANCE_ID: &str = "6f1c1f43-6c55-4f0e-9a43-1c7a2a4c1a04";

fn setup() -> Connection {
    let conn = crate::database::test_connection();
    for (id, provider, account) in [
        ("harness-one", "harness", "athlete-subject"),
        ("garmin-one", "garmin", "123"),
    ] {
        provider_connections::connect(
            &conn,
            &ConnectedProvider {
                id,
                provider,
                external_account_id: account,
                display_name: None,
                time_zone: None,
                connected_at_unix_ms: 1,
            },
        )
        .unwrap();
    }
    conn
}

/// Both fixture pages, as the client returns them after a complete walk.
fn fixture_workouts() -> Vec<ScheduledWorkout> {
    [
        include_str!("../../../testdata/providers/harness/scheduled-workouts-page-1.json"),
        include_str!("../../../testdata/providers/harness/scheduled-workouts-page-2.json"),
    ]
    .iter()
    .flat_map(|page| {
        let page: serde_json::Value = serde_json::from_str(page).unwrap();
        serde_json::from_value::<Vec<ScheduledWorkout>>(page["items"].clone()).unwrap()
    })
    .collect()
}

fn sync(conn: &mut Connection, workouts: &[ScheduledWorkout], time: i64) -> PlanSyncReport {
    persist_window(
        conn,
        "harness-one",
        WINDOW_START,
        WINDOW_END,
        workouts,
        time,
    )
    .unwrap()
}

fn row(
    conn: &Connection,
    id: &str,
) -> Option<scheduled_workouts::ScheduledWorkoutWithDefinitionRow> {
    scheduled_workouts::get_by_provider_event(conn, "harness-one", id).unwrap()
}

fn find<'a>(workouts: &'a mut [ScheduledWorkout], id: &str) -> &'a mut ScheduledWorkout {
    workouts
        .iter_mut()
        .find(|workout| workout.id == id)
        .unwrap()
}

#[test]
fn cycling_workouts_are_cached_with_placement_and_other_sports_are_skipped() {
    let mut conn = setup();
    let report = sync(&mut conn, &fixture_workouts(), 10);
    assert_eq!((report.inserted, report.unsupported), (2, 0));
    assert!(report.issues.is_empty());
    assert!(row(&conn, RUN_ID).is_none());
    assert!(row(&conn, STRENGTH_ID).is_none());

    let timed = row(&conn, THRESHOLD_ID).unwrap();
    assert_eq!(timed.schedule.scheduled_date_local, "2030-01-02");
    assert_eq!(
        timed.schedule.scheduled_time_local.as_deref(),
        Some("07:30:00")
    );
    assert_eq!(
        timed.schedule.scheduled_time_zone.as_deref(),
        Some("Europe/Zurich")
    );
    assert_eq!(timed.schedule.external_revision.as_deref(), Some("1"));
    assert_eq!(timed.definition.origin.as_deref(), Some("harness"));
    let spec = WorkoutSpec::from_json(&timed.definition.tpw_json).unwrap();
    assert_eq!(spec.title, "Synthetic threshold builder");
    assert_eq!(spec.duration_seconds().unwrap(), 2340);
    let compiled = spec.compile().unwrap();
    // Absolute watts stay absolute; relative targets follow TrainerPro FTP.
    assert_eq!(compiled.target_power_w_at(600, 200, 1.0), Some(250));
    assert_eq!(compiled.target_power_w_at(900, 200, 1.0), Some(110));

    let all_day = row(&conn, ENDURANCE_ID).unwrap();
    assert_eq!(all_day.schedule.scheduled_time_local, None);
    assert_eq!(all_day.schedule.scheduled_time_zone, None);
    assert_eq!(all_day.schedule.external_revision.as_deref(), Some("2"));

    assert!(workout_definitions::list_local(&conn).unwrap().is_empty());
    let connection = provider_connections::get(&conn, "harness-one")
        .unwrap()
        .unwrap();
    assert_eq!(connection.last_sync_succeeded_at_unix_ms, Some(10));
    assert_eq!(connection.last_sync_error, None);
}

#[test]
fn revisions_and_moves_update_in_place_and_repeats_are_unchanged() {
    let mut conn = setup();
    let mut workouts = fixture_workouts();
    sync(&mut conn, &workouts, 10);
    let original = row(&conn, THRESHOLD_ID).unwrap();
    assert_eq!(sync(&mut conn, &workouts, 20).unchanged, 2);

    let revised = find(&mut workouts, THRESHOLD_ID);
    revised.revision = 2;
    revised.data.date = "2030-01-03".into();
    revised.data.local_time = Some("18:00:00.000000".into());
    revised.data.workout_definition.as_mut().unwrap()["title"] = json!("Revised by Harness");
    let report = sync(&mut conn, &workouts, 30);
    assert_eq!((report.updated, report.unchanged), (1, 1));

    let updated = row(&conn, THRESHOLD_ID).unwrap();
    assert_eq!(updated.schedule.id, original.schedule.id);
    assert_eq!(updated.definition.id, original.definition.id);
    assert_eq!(updated.schedule.scheduled_date_local, "2030-01-03");
    assert_eq!(
        updated.schedule.scheduled_time_local.as_deref(),
        Some("18:00:00")
    );
    assert_eq!(updated.schedule.external_revision.as_deref(), Some("2"));
    assert_eq!(
        WorkoutSpec::from_json(&updated.definition.tpw_json)
            .unwrap()
            .title,
        "Revised by Harness"
    );
}

#[test]
fn cancelled_or_missing_workouts_are_retired_only_inside_the_window() {
    let mut conn = setup();
    let mut workouts = fixture_workouts();
    sync(&mut conn, &workouts, 10);
    // An earlier read cached a workout beyond today's window.
    let mut later = workouts[0].clone();
    later.id = "outside-window".into();
    later.data.date = "2030-02-01".into();
    persist_window(
        &mut conn,
        "harness-one",
        "2030-02-01",
        "2030-02-02",
        &[later],
        10,
    )
    .unwrap();

    find(&mut workouts, ENDURANCE_ID).state = ScheduledWorkoutState::Cancelled;
    workouts.retain(|workout| workout.id != THRESHOLD_ID);
    assert_eq!(sync(&mut conn, &workouts, 20).removed, 2);
    assert_eq!(
        row(&conn, THRESHOLD_ID)
            .unwrap()
            .schedule
            .removed_at_unix_ms,
        Some(20)
    );
    assert_eq!(
        row(&conn, ENDURANCE_ID)
            .unwrap()
            .schedule
            .removed_at_unix_ms,
        Some(20)
    );
    assert_eq!(
        row(&conn, "outside-window")
            .unwrap()
            .schedule
            .removed_at_unix_ms,
        None
    );

    // A reappearing workout keeps its local identity.
    let original = row(&conn, THRESHOLD_ID).unwrap();
    sync(&mut conn, &fixture_workouts(), 30);
    let restored = row(&conn, THRESHOLD_ID).unwrap();
    assert_eq!(restored.schedule.id, original.schedule.id);
    assert_eq!(restored.schedule.removed_at_unix_ms, None);
}

#[test]
fn invalid_cycling_definitions_are_issues_that_keep_the_last_good_copy() {
    let mut conn = setup();
    let mut workouts = fixture_workouts();
    sync(&mut conn, &workouts, 10);
    let original = row(&conn, THRESHOLD_ID).unwrap();

    let broken = find(&mut workouts, THRESHOLD_ID);
    broken.revision = 2;
    broken.data.workout_definition.as_mut().unwrap()["prescription"]["steps"] = json!([]);
    let mut running_labelled_cycling = workouts[1].clone();
    running_labelled_cycling.id = "mislabelled".into();
    running_labelled_cycling.data.sport = "cycling".into();
    let mut missing_definition = workouts[2].clone();
    missing_definition.id = "no-definition".into();
    missing_definition.data.sport = "cycling".into();
    workouts.extend([running_labelled_cycling, missing_definition]);

    let report = sync(&mut conn, &workouts, 20);
    assert_eq!(report.unsupported, 3);
    assert_eq!(report.issues.len(), 3);
    assert!(report.issues[0].starts_with("Synthetic threshold builder (2030-01-02): "));
    assert_eq!(report.removed, 0);
    assert_eq!(row(&conn, THRESHOLD_ID).unwrap(), original);
    assert!(row(&conn, "mislabelled").is_none());
    assert!(row(&conn, ENDURANCE_ID).is_some());
    assert!(provider_connections::get(&conn, "harness-one")
        .unwrap()
        .unwrap()
        .last_sync_error
        .unwrap()
        .starts_with("3 Harness workout(s) could not be synchronized."));
}

#[test]
fn inconsistent_windows_never_mutate_the_cache() {
    let mut conn = setup();
    sync(&mut conn, &fixture_workouts(), 10);
    let original = row(&conn, THRESHOLD_ID).unwrap();
    let mut outside = fixture_workouts();
    outside[0].data.date = "2030-02-01".into();
    let mut duplicate = fixture_workouts();
    duplicate.push(duplicate[0].clone());
    let mut bad_time = fixture_workouts();
    bad_time[0].data.local_time = Some("7 am".into());
    for workouts in [outside, duplicate, bad_time] {
        assert!(persist_window(
            &mut conn,
            "harness-one",
            WINDOW_START,
            WINDOW_END,
            &workouts,
            20
        )
        .is_err());
        assert_eq!(row(&conn, THRESHOLD_ID).unwrap(), original);
    }
    assert_eq!(
        persist_window(&mut conn, "garmin-one", WINDOW_START, WINDOW_END, &[], 20)
            .unwrap_err()
            .code,
        "harness_connection"
    );
    assert_eq!(
        persist_window(&mut conn, "harness-one", WINDOW_END, WINDOW_START, &[], 20)
            .unwrap_err()
            .code,
        "harness_date_range"
    );
}
