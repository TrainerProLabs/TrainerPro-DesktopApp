//! Riding: the simulated trainer and heart-rate monitor drive a workout
//! through the player commands, from load to a finalized Activity.
//!
//! Runs only with `--features simulator`, as CI's coverage step does.
#![cfg(feature = "simulator")]

mod support;

use serde_json::{json, Value};
use support::http::unreachable_origin;
use support::providers::*;
use support::ride::{SHORT_RIDE, SHORT_RIDE_DURATION_S};
use support::{eventually, garmin_tokens, Launched, Origins, Profile, GARMIN};

const SHORT_RIDE_SCHEDULE_ID: u64 = 6001;
const RAISED_INTENSITY: f64 = 1.1;
/// Riding time to accumulate before acting mid-ride.
const SETTLE_RIDE_S: u64 = 1;
/// Long enough that a paused ride would have advanced if the pause leaked.
const PAUSE_HOLD: std::time::Duration = std::time::Duration::from_millis(1_500);

fn offline() -> Origins {
    Origins {
        garmin: unreachable_origin(),
        harness: unreachable_origin(),
    }
}

/// Load a workout and start riding it on the simulators.
fn start(app: &Launched, workout_id: &str, scheduled_workout_id: Option<&str>) -> Value {
    let loaded = app.ok(
        "load_workout",
        json!({"id": workout_id, "scheduledWorkoutId": scheduled_workout_id}),
    );
    assert_eq!(loaded["phase"], "ready", "{loaded}");
    app.ok("start_ride", json!({}));
    app.wait_for_phase("riding")
}

#[test]
fn a_scheduled_ride_completes_records_an_activity_and_leaves_next_up() {
    let garmin = GarminStub::start(vec![GarminOccurrence {
        schedule_id: SHORT_RIDE_SCHEDULE_ID,
        workout_id: GARMIN_SHORT_RIDE_WORKOUT,
        days_from_today: 0,
    }]);
    let profile = Profile::new();
    let app = profile.launch(&Origins {
        garmin: garmin.origin().into(),
        harness: unreachable_origin(),
    });
    profile.connect(&GARMIN, garmin_tokens());
    app.refresh(&GARMIN).unwrap();
    let next_up = app.ok("list_next_up", json!({}));
    let scheduled = &next_up.as_array().unwrap()[0];
    let scheduled_workout_id = scheduled["scheduled_workout_id"].as_str().unwrap();
    let workout_id = scheduled["workout"]["id"].as_str().unwrap();

    app.connect_simulators();
    let recorded = app.record_events("activity_recorded");
    start(&app, workout_id, Some(scheduled_workout_id));
    app.wait_for_phase("finished");
    eventually("the finished ride is announced", || {
        !recorded.snapshot().is_empty()
    });
    app.ok("clear_ride", json!({}));

    let summary = &recorded.snapshot()[0];
    assert_eq!(summary["scheduled_workout_id"], scheduled_workout_id);
    assert!(
        summary["completed_pct"].as_f64().unwrap() >= 80.0,
        "{summary}"
    );
    let activities = app.activities();
    assert_eq!(activities.len(), 1);
    assert_eq!(activities[0]["id"], summary["activity_id"]);

    // The FIT artifact is a decodable ride with power and heart rate.
    let fit = std::fs::read(summary["fit_path"].as_str().unwrap()).unwrap();
    let decoded = tp_core::fit::decode_activity(&fit).expect("decode recorded FIT");
    assert!(decoded.duration_seconds >= (SHORT_RIDE_DURATION_S - 1) as f64);
    assert!(decoded.records.iter().any(|r| r.power_watts.is_some()));
    assert!(decoded.records.iter().any(|r| r.heart_rate_bpm.is_some()));

    assert!(
        app.scheduled_names().is_empty(),
        "a fulfilled occurrence leaves Next Up"
    );
}

#[test]
fn a_paused_ride_stops_the_clock_until_it_resumes() {
    let profile = Profile::new();
    let app = profile.launch(&offline());
    app.connect_simulators();
    let workout_id = app.import_workout(SHORT_RIDE);
    start(&app, &workout_id, None);
    app.wait_for_ride_s(SETTLE_RIDE_S);

    app.ok("pause_ride", json!({}));
    let paused = app.wait_for_phase("paused");
    std::thread::sleep(PAUSE_HOLD);
    assert_eq!(app.player_state()["ride_s"], paused["ride_s"]);

    app.ok("resume_ride", json!({}));
    app.wait_for_phase("riding");
    app.wait_for_ride_s(paused["ride_s"].as_u64().unwrap() + SETTLE_RIDE_S);
    let summary = app.ok("end_ride", json!({}));
    assert!(
        summary["timer_s"].as_u64().unwrap() < summary["elapsed_s"].as_u64().unwrap(),
        "the pause is elapsed time but not timer time: {summary}"
    );
    assert_eq!(app.activities().len(), 1);
}

#[test]
fn intensity_and_skips_steer_the_workout_to_completion() {
    let profile = Profile::new();
    let app = profile.launch(&offline());
    app.connect_simulators();
    let workout_id = app.import_workout(SHORT_RIDE);
    let riding = start(&app, &workout_id, None);
    let base_target_w = riding["target_power_w"].as_u64().unwrap() as f64;

    app.ok("set_intensity", json!({"pct": RAISED_INTENSITY}));
    eventually("the target scales with intensity", || {
        let state = app.player_state();
        state["intensity"] == RAISED_INTENSITY
            && state["target_power_w"].as_u64().unwrap() as f64
                == (base_target_w * RAISED_INTENSITY).round()
    });

    let recorded = app.record_events("activity_recorded");
    app.ok("skip_segment", json!({}));
    eventually("the second segment is current", || {
        app.player_state()["seg_idx"] == 1
    });
    app.ok("skip_segment", json!({}));
    app.wait_for_phase("finished");
    eventually("skipping the last segment finalizes the ride", || {
        !recorded.snapshot().is_empty()
    });
    assert_eq!(app.activities().len(), 1);
    let stored_intensity: f64 = profile
        .db()
        .query_row(
            "SELECT final_intensity_multiplier FROM activities",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(stored_intensity, RAISED_INTENSITY);
}

#[test]
fn a_trainer_disconnect_mid_ride_pauses_and_keeps_the_recording() {
    let profile = Profile::new();
    let app = profile.launch(&offline());
    app.connect_simulators();
    let workout_id = app.import_workout(SHORT_RIDE);
    start(&app, &workout_id, None);
    app.wait_for_ride_s(SETTLE_RIDE_S);

    // Subscribe before the disconnect so the transition cannot be missed.
    let device_status = app.record_events("device_status");
    let toasts = app.record_events("toast");
    app.ok("disconnect_device", json!({"role": "trainer"}));

    app.wait_for_phase("paused");
    eventually("the trainer reports disconnected", || {
        device_status.any(|s| s["role"] == "trainer" && s["status"] == "disconnected")
    });
    eventually("the rider is told why the ride paused", || {
        toasts.any(|t| {
            t["message"]
                .as_str()
                .is_some_and(|m| m.contains("trainer disconnected"))
        })
    });

    let summary = app.ok("end_ride", json!({}));
    assert!(
        summary["timer_s"].as_u64().unwrap() >= SETTLE_RIDE_S,
        "{summary}"
    );
    assert_eq!(app.activities().len(), 1);
}

#[test]
fn unstarted_and_deleted_rides_leave_nothing_behind() {
    let profile = Profile::new();
    let app = profile.launch(&offline());
    app.connect_simulators();
    let workout_id = app.import_workout(SHORT_RIDE);

    // Loading over a ride that never started drops it without a record.
    app.ok(
        "load_workout",
        json!({"id": workout_id, "scheduledWorkoutId": null}),
    );
    start(&app, &workout_id, None);
    assert_eq!(
        app.error_code(
            "load_workout",
            json!({"id": workout_id, "scheduledWorkoutId": null})
        ),
        "ride_active"
    );
    app.wait_for_ride_s(SETTLE_RIDE_S);
    let summary = app.ok("end_ride", json!({}));
    assert_eq!(app.activities().len(), 1);

    let fit_path = summary["fit_path"].as_str().unwrap().to_owned();
    assert!(std::path::Path::new(&fit_path).exists());
    app.ok("delete_activity", json!({"id": summary["activity_id"]}));
    assert!(app.activities().is_empty());
    assert!(!std::path::Path::new(&fit_path).exists());
}
