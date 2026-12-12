//! A rider with Garmin and Harness connected. Harness also delivers its
//! sessions to the Garmin calendar; each session must appear once, and one
//! provider's failure must not hide the other's workouts.

mod support;

use support::http::SERVICE_UNAVAILABLE;

use support::providers::*;
use support::{garmin_tokens, harness_tokens, Origins, Profile, GARMIN, HARNESS};

fn both_connected() -> (GarminStub, HarnessStub, Profile) {
    let garmin = GarminStub::start(vec![
        GarminOccurrence {
            schedule_id: 7001,
            workout_id: GARMIN_CYCLING_WORKOUT,
            days_from_today: 2,
        },
        GarminOccurrence {
            schedule_id: 7002,
            workout_id: GARMIN_HARNESS_DELIVERY_WORKOUT,
            days_from_today: 1,
        },
    ]);
    let harness = HarnessStub::start();
    let profile = Profile::new();
    (garmin, harness, profile)
}

fn launch(profile: &Profile, garmin: &GarminStub, harness: &HarnessStub) -> support::Launched {
    profile.launch(&Origins {
        garmin: garmin.origin().into(),
        harness: harness.origin().into(),
    })
}

fn sorted(mut names: Vec<String>) -> Vec<String> {
    names.sort();
    names
}

#[test]
fn a_harness_session_delivered_to_garmin_appears_once() {
    let (garmin, harness, profile) = both_connected();
    let app = launch(&profile, &garmin, &harness);
    profile.connect(&GARMIN, garmin_tokens());
    profile.connect(&HARNESS, harness_tokens(harness.origin()));
    app.refresh(&GARMIN).unwrap();
    app.refresh(&HARNESS).unwrap();

    assert_eq!(
        sorted(app.scheduled_names()),
        [
            GARMIN_CYCLING_NAME,
            HARNESS_ENDURANCE_NAME,
            HARNESS_THRESHOLD_NAME
        ]
    );

    // The Garmin copy stays stored and returns once Harness is disconnected.
    app.ok(
        "disconnect_provider",
        serde_json::json!({"connectionId": HARNESS.id}),
    );
    assert_eq!(
        sorted(app.scheduled_names()),
        [GARMIN_CYCLING_NAME, GARMIN_HARNESS_DELIVERY_NAME]
    );
}

#[test]
fn one_provider_failing_leaves_the_other_working() {
    let (garmin, harness, profile) = both_connected();
    let app = launch(&profile, &garmin, &harness);
    profile.connect(&GARMIN, garmin_tokens());
    profile.connect(&HARNESS, harness_tokens(harness.origin()));
    app.refresh(&GARMIN).unwrap();
    app.refresh(&HARNESS).unwrap();
    let everything = sorted(app.scheduled_names());

    harness.fail_with(Some(SERVICE_UNAVAILABLE));
    assert_eq!(
        app.refresh(&HARNESS).unwrap_err()["code"],
        "harness_unavailable"
    );
    app.refresh(&GARMIN).unwrap();
    assert_eq!(app.connection("garmin")["state"], "connected");
    assert_eq!(sorted(app.scheduled_names()), everything);

    harness.fail_with(None);
    garmin.fail_with(Some(SERVICE_UNAVAILABLE));
    assert_eq!(app.refresh(&GARMIN).unwrap_err()["code"], "garmin_protocol");
    app.refresh(&HARNESS).unwrap();
    assert_eq!(app.connection("harness")["state"], "connected");
    assert_eq!(sorted(app.scheduled_names()), everything);
}
