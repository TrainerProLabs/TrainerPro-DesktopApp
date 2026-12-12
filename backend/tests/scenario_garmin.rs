//! A rider with only Garmin connected: plan sync, Activity upload, provider
//! failures, offline restarts and disconnect.

mod support;

use serde_json::json;
use support::http::{unreachable_origin, SERVICE_UNAVAILABLE};
use support::providers::*;
use support::{expired_garmin_tokens, garmin_tokens, Origins, Profile, GARMIN};

const RIDE_ID: &str = "ride-1";
const RIDE_NAME: &str = "Morning sweet spot";

fn calendar() -> Vec<GarminOccurrence> {
    vec![
        // One definition scheduled twice, and one Garmin cannot execute.
        GarminOccurrence {
            schedule_id: 5001,
            workout_id: GARMIN_CYCLING_WORKOUT,
            days_from_today: 1,
        },
        GarminOccurrence {
            schedule_id: 5002,
            workout_id: GARMIN_CYCLING_WORKOUT,
            days_from_today: 5,
        },
        GarminOccurrence {
            schedule_id: 5003,
            workout_id: GARMIN_HEART_RATE_WORKOUT,
            days_from_today: 2,
        },
    ]
}

fn origins(garmin: &GarminStub) -> Origins {
    Origins {
        garmin: garmin.origin().into(),
        harness: unreachable_origin(),
    }
}

#[test]
fn scheduled_garmin_workouts_sync_once_into_next_up() {
    let garmin = GarminStub::start(calendar());
    let profile = Profile::new();
    let app = profile.launch(&origins(&garmin));
    profile.connect(&GARMIN, garmin_tokens());
    assert_eq!(app.connection("garmin")["state"], "connected");

    let first = app.refresh(&GARMIN).unwrap();
    assert_eq!(first["inserted"], 2, "{first}");
    assert_eq!(first["unsupported"], 1, "{first}");
    assert_eq!(first["issues"].as_array().unwrap().len(), 1, "{first}");
    assert_eq!(
        app.scheduled_names(),
        [GARMIN_CYCLING_NAME, GARMIN_CYCLING_NAME]
    );

    let second = app.refresh(&GARMIN).unwrap();
    assert_eq!(
        (second["inserted"].as_u64(), second["unchanged"].as_u64()),
        (Some(0), Some(2)),
        "{second}"
    );
    assert_eq!(app.scheduled_names().len(), 2);
    assert_eq!(app.ok("list_activities", json!({})), json!([]));

    // The heart-rate workout is a sync issue; the executable ones still load.
    let status = &app.connection("garmin")["plan_source"];
    let sync_error = status["last_sync_error"].as_str().unwrap();
    assert!(
        sync_error.contains("could not be synchronized"),
        "{sync_error}"
    );
}

#[test]
fn a_garmin_outage_keeps_the_cache_and_cached_workouts_survive_an_offline_restart() {
    let garmin = GarminStub::start(calendar());
    let profile = Profile::new();
    {
        let app = profile.launch(&origins(&garmin));
        profile.connect(&GARMIN, garmin_tokens());
        app.refresh(&GARMIN).unwrap();

        garmin.fail_with(Some(SERVICE_UNAVAILABLE));
        let error = app.refresh(&GARMIN).unwrap_err();
        assert_eq!(error["code"], "garmin_protocol");
        let connection = app.connection("garmin");
        assert_eq!(connection["state"], "connected");
        assert!(connection["plan_source"]["last_sync_error"].is_string());
        assert_eq!(app.scheduled_names().len(), 2);
    }

    let offline = profile.launch(&Origins {
        garmin: unreachable_origin(),
        harness: unreachable_origin(),
    });
    assert_eq!(offline.scheduled_names().len(), 2);
    assert_eq!(
        offline.refresh(&GARMIN).unwrap_err()["code"],
        "garmin_network"
    );
    assert_eq!(offline.scheduled_names().len(), 2);
}

#[test]
fn an_activity_uploads_once_and_disconnect_keeps_activities_and_receipts() {
    let garmin = GarminStub::start(calendar());
    let profile = Profile::new();
    let app = profile.launch(&origins(&garmin));
    profile.connect(&GARMIN, garmin_tokens());
    app.refresh(&GARMIN).unwrap();
    profile.record_activity(RIDE_ID, RIDE_NAME);

    let upload = json!({"connectionId": GARMIN.id, "activityId": RIDE_ID});
    let receipt = app.ok("upload_activity", upload.clone());
    assert_eq!(receipt["remote_activity_id"], GARMIN_UPLOADED_ACTIVITY_ID);
    let described = garmin.requests_to(&format!(
        "/activity-service/activity/{GARMIN_UPLOADED_ACTIVITY_ID}"
    ));
    assert_eq!(described.len(), 1);
    let description: serde_json::Value = serde_json::from_slice(&described[0].body).unwrap();
    assert_eq!(description["activityName"], RIDE_NAME);

    // A confirmed upload is never sent again.
    assert_eq!(app.ok("upload_activity", upload), receipt);
    assert_eq!(garmin.requests_to(GARMIN_UPLOAD_PATH).len(), 1);
    let uploads = &app.connection("garmin")["activity_destination"]["uploads"];
    assert_eq!(uploads.as_array().unwrap().len(), 1);

    app.ok("disconnect_provider", json!({"connectionId": GARMIN.id}));
    assert_eq!(app.connection("garmin")["state"], "disconnected");
    assert!(profile.credential(&GARMIN).is_none());
    assert!(app.scheduled_names().is_empty());
    let activities = app.ok("list_activities", json!({}));
    assert_eq!(activities.as_array().unwrap().len(), 1);
    assert_eq!(profile.count("SELECT count(*) FROM activity_uploads"), 1);
}

#[test]
fn a_rejected_refresh_token_requires_signing_in_again() {
    let garmin = GarminStub::start(calendar());
    let profile = Profile::new();
    let app = profile.launch(&origins(&garmin));
    profile.connect(&GARMIN, expired_garmin_tokens());

    let error = app.refresh(&GARMIN).unwrap_err();
    assert_eq!(error["code"], "provider_authentication");
    assert_eq!(app.connection("garmin")["state"], "needs_sign_in");
    assert!(profile.credential(&GARMIN).is_none());
    assert_eq!(garmin.requests_to(GARMIN_TOKEN_PATH).len(), 1);
    assert!(garmin.requests_to(GARMIN_SCHEDULE_PATH).is_empty());
}
