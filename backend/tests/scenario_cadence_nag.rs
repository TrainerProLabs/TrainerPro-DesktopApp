//! The cadence nagger: saved through the settings commands, then heard as
//! `cadence_nag` events while the simulated trainer pedals at about 88 rpm.
//!
//! Runs only with `--features simulator`, as CI's coverage step does.
#![cfg(feature = "simulator")]

mod support;

use std::time::Duration;

use serde_json::{json, Value};
use support::http::unreachable_origin;
use support::ride::CADENCE_NAG_RIDE;
use support::{eventually, Events, Launched, Origins, Profile};

const TOO_SLOW_SEGMENT: u64 = 0;
const TOO_FAST_SEGMENT: u64 = 1;
const ON_TARGET_SEGMENT: u64 = 2;
/// The quickest nagging the settings allow: the first nag comes after 5 s to
/// settle plus 1 s off target, and repeats every 5 s.
const FIRST_NAG_RIDE_S: u64 = 6;
const REPEAT_S: u64 = 5;
/// Ticks and events take a moment; nothing else is due within this.
const SLACK_S: u64 = 2;

fn launch(profile: &Profile) -> Launched {
    profile.launch(&Origins {
        garmin: unreachable_origin(),
        harness: unreachable_origin(),
    })
}

/// Change nagger settings the way the screens do: the whole settings object
/// goes back with the nagger's part edited. Returns what the backend kept.
fn set_nagger(app: &Launched, changes: Value) -> Value {
    let mut settings = app.ok("get_settings", json!({}));
    for (key, value) in changes.as_object().unwrap() {
        settings["cadence_nag"][key] = value.clone();
    }
    app.ok("update_settings", json!({"settings": settings}))["cadence_nag"].clone()
}

/// Start the fixture on the simulators at `segment`, recording nags.
fn ride(app: &Launched, segment: u64) -> Events {
    let workout_id = app.import_workout(CADENCE_NAG_RIDE);
    ride_workout(app, &workout_id, segment)
}

fn ride_workout(app: &Launched, workout_id: &str, segment: u64) -> Events {
    app.connect_simulators();
    app.ok(
        "load_workout",
        json!({"id": workout_id, "scheduledWorkoutId": null}),
    );
    app.ok("go_to_segment", json!({"index": segment}));
    let nags = app.record_events("cadence_nag");
    app.ok("start_ride", json!({}));
    app.wait_for_phase("riding");
    nags
}

fn quick_nagger(changes: Value) -> Value {
    let mut settings = json!({
        "enabled": true, "first_nag_delay_s": 1, "repeat_interval_s": REPEAT_S, "max_nags": null,
    });
    for (key, value) in changes.as_object().unwrap() {
        settings[key] = value.clone();
    }
    settings
}

#[test]
fn pedalling_too_slowly_nags_repeats_and_stops_at_the_maximum() {
    let profile = Profile::new();
    let app = launch(&profile);
    set_nagger(
        &app,
        quick_nagger(json!({"max_nags": 3, "pacer_volume_pct": 45})),
    );
    let nags = ride(&app, TOO_SLOW_SEGMENT);

    app.wait_for_ride_s(FIRST_NAG_RIDE_S - SLACK_S);
    assert!(nags.snapshot().is_empty(), "the rider gets time to settle");
    app.wait_for_ride_s(FIRST_NAG_RIDE_S + SLACK_S);
    assert_eq!(
        nags.snapshot(),
        [json!({
            "direction": "too_slow",
            "target_cadence_rpm": 100,
            "shake_enabled": true,
            "pacer_volume_pct": 45,
        })]
    );
    app.wait_for_ride_s(FIRST_NAG_RIDE_S + 3 * REPEAT_S + SLACK_S);
    assert_eq!(nags.snapshot().len(), 3);
    app.ok("end_ride", json!({}));
}

#[test]
fn pedalling_too_fast_nags_until_the_nagger_is_turned_off_mid_ride() {
    let profile = Profile::new();
    let app = launch(&profile);
    set_nagger(
        &app,
        quick_nagger(json!({
            "limit_unit": "percent", "shake_enabled": false, "pacer_enabled": false,
        })),
    );
    let nags = ride(&app, TOO_FAST_SEGMENT);
    eventually("the first nag arrives", || !nags.snapshot().is_empty());
    assert_eq!(
        nags.snapshot(),
        [json!({
            "direction": "too_fast",
            "target_cadence_rpm": 75,
            "shake_enabled": false,
            "pacer_volume_pct": null,
        })]
    );

    let kept = set_nagger(&app, json!({"enabled": false}));
    assert_eq!(kept["limit_unit"], "percent", "only the switch changes");
    app.wait_for_ride_s(FIRST_NAG_RIDE_S + REPEAT_S + SLACK_S);
    assert_eq!(nags.snapshot().len(), 1, "off means off at once");

    // Back on, the same drift is judged afresh and nags again.
    set_nagger(&app, json!({"enabled": true}));
    eventually("nagging returns", || nags.snapshot().len() == 2);
    app.ok("end_ride", json!({}));
}

#[test]
fn holding_the_target_and_pausing_stay_quiet() {
    let profile = Profile::new();
    let app = launch(&profile);
    set_nagger(&app, quick_nagger(json!({})));
    let nags = ride(&app, ON_TARGET_SEGMENT);
    app.wait_for_ride_s(FIRST_NAG_RIDE_S + SLACK_S);
    assert!(nags.snapshot().is_empty(), "88 rpm holds an 88 rpm target");

    // Off target from here, but a paused rider is not riding.
    app.ok("go_to_segment", json!({"index": TOO_SLOW_SEGMENT}));
    app.ok("pause_ride", json!({}));
    app.wait_for_phase("paused");
    std::thread::sleep(Duration::from_secs(FIRST_NAG_RIDE_S + SLACK_S));
    assert!(nags.snapshot().is_empty(), "no nag while paused");

    app.ok("resume_ride", json!({}));
    eventually("riding off target nags", || !nags.snapshot().is_empty());
    app.ok("end_ride", json!({}));
}

#[test]
fn riding_into_a_fifteen_second_interval_never_nags_at_the_default_timing() {
    let profile = Profile::new();
    let app = launch(&profile);
    set_nagger(&app, json!({"enabled": true}));
    // The short interval is reached by the clock, not a skip: the tick that
    // ends the lead-in must not count towards settling into the next one.
    let interval = |duration_s: u32, cadence_rpm: u32| {
        json!({
            "kind": "simple", "duration_s": duration_s, "power_pct": 60, "cadence_rpm": cadence_rpm,
        })
    };
    let created = app.ok(
        "create_workout",
        json!({"draft": {
            "name": "Short interval", "description": "",
            "nodes": [interval(2, 88), interval(15, 100)],
        }}),
    );
    let nags = ride_workout(&app, created["summary"]["id"].as_str().unwrap(), 0);
    app.wait_for_phase("finished");
    assert!(nags.snapshot().is_empty(), "{:?}", nags.snapshot());
}

#[test]
fn losing_the_trainer_ends_the_nagging() {
    let profile = Profile::new();
    let app = launch(&profile);
    set_nagger(&app, quick_nagger(json!({})));
    let nags = ride(&app, TOO_SLOW_SEGMENT);
    eventually("the first nag arrives", || !nags.snapshot().is_empty());

    app.ok("disconnect_device", json!({"role": "trainer"}));
    app.wait_for_phase("paused");
    std::thread::sleep(Duration::from_secs(REPEAT_S + SLACK_S));
    assert_eq!(nags.snapshot().len(), 1);
    app.ok("end_ride", json!({}));
}

#[test]
fn the_nagger_is_off_until_chosen_and_choices_survive_a_restart() {
    let profile = Profile::new();
    let defaults = json!({
        "enabled": false, "limit_unit": "rpm",
        "below_target_rpm": 7, "above_target_rpm": 7,
        "below_target_pct": 10, "above_target_pct": 10,
        "first_nag_delay_s": 3, "repeat_interval_s": 8, "max_nags": 3,
        "shake_enabled": true, "pacer_enabled": true, "pacer_volume_pct": 60,
    });
    let chosen = json!({
        "enabled": true, "limit_unit": "percent",
        "below_target_rpm": 5, "above_target_rpm": 9,
        "below_target_pct": 8, "above_target_pct": 12,
        "first_nag_delay_s": 2, "repeat_interval_s": 10, "max_nags": null,
        "shake_enabled": false, "pacer_enabled": false, "pacer_volume_pct": 35,
    });
    {
        let app = launch(&profile);
        assert_eq!(app.ok("get_settings", json!({}))["cadence_nag"], defaults);
        assert_eq!(set_nagger(&app, chosen.clone()), chosen);
    }
    let app = launch(&profile);
    assert_eq!(app.ok("get_settings", json!({}))["cadence_nag"], chosen);

    // A profile from before the nagger has no row; a damaged one is unreadable.
    for stored in [None, Some("not json")] {
        profile
            .db()
            .execute("DELETE FROM settings WHERE key = 'cadence_nag'", [])
            .unwrap();
        if let Some(stored) = stored {
            profile
                .db()
                .execute(
                    "INSERT INTO settings(key, value) VALUES ('cadence_nag', ?1)",
                    [stored],
                )
                .unwrap();
        }
        assert_eq!(app.ok("get_settings", json!({}))["cadence_nag"], defaults);
    }
}

#[test]
fn out_of_range_choices_are_clamped() {
    let profile = Profile::new();
    let app = launch(&profile);
    let numbers = |value: u32| {
        json!({
            "below_target_rpm": value, "above_target_rpm": value,
            "below_target_pct": value, "above_target_pct": value,
            "first_nag_delay_s": value, "repeat_interval_s": value,
            "max_nags": value, "pacer_volume_pct": value,
        })
    };
    for (value, margin, delay_s, repeat_s, max_nags, volume_pct) in
        [(0, 3, 1, 5, 1, 5), (999, 25, 10, 30, 5, 100)]
    {
        let kept = set_nagger(&app, numbers(value));
        assert_eq!(kept["below_target_rpm"], margin);
        assert_eq!(kept["above_target_rpm"], margin);
        assert_eq!(kept["below_target_pct"], margin);
        assert_eq!(kept["above_target_pct"], margin);
        assert_eq!(kept["first_nag_delay_s"], delay_s);
        assert_eq!(kept["repeat_interval_s"], repeat_s);
        assert_eq!(kept["max_nags"], max_nags);
        assert_eq!(kept["pacer_volume_pct"], volume_pct);
    }
    assert_eq!(set_nagger(&app, json!({"max_nags": 4}))["max_nags"], 5);
}
