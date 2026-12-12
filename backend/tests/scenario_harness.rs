//! A rider with only Harness connected: schedule paging, sport filtering,
//! sign-in expiry and transient outages.

mod support;

use serde_json::json;
use support::http::{unreachable_origin, SERVICE_UNAVAILABLE, UNAUTHORIZED};
use support::providers::*;
use support::{harness_tokens, Origins, Profile, HARNESS};

const HARNESS_FIXTURE_TIME_ZONE: &str = "Europe/Zurich";
const HARNESS_FIXTURE_LOCAL_TIME: &str = "07:30:00";

fn launch(profile: &Profile, harness: &HarnessStub) -> support::Launched {
    let app = profile.launch(&Origins {
        garmin: unreachable_origin(),
        harness: harness.origin().into(),
    });
    profile.connect(&HARNESS, harness_tokens(harness.origin()));
    app
}

#[test]
fn cycling_sessions_sync_with_their_placement_and_other_sports_are_skipped() {
    let harness = HarnessStub::start();
    let profile = Profile::new();
    let app = launch(&profile, &harness);
    assert_eq!(app.connection("harness")["state"], "connected");

    let report = app.refresh(&HARNESS).unwrap();
    assert_eq!(report["inserted"], 2, "{report}");
    assert_eq!(report["issues"], json!([]), "{report}");
    let pages = harness.requests_to(HARNESS_SCHEDULE_PATH);
    assert_eq!(pages.len(), 2);
    assert!(pages[1].query.contains_key("after"));
    assert_eq!(pages[0].query["view"], "current");

    let next_up = app.ok("list_next_up", json!({}));
    let scheduled: Vec<_> = next_up
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item["kind"] == "scheduled")
        .collect();
    assert_eq!(scheduled.len(), 2);
    let threshold = scheduled
        .iter()
        .find(|item| item["workout"]["name"] == HARNESS_THRESHOLD_NAME)
        .unwrap();
    assert_eq!(threshold["placement"]["date_local"], day_from_today(1));
    assert_eq!(
        threshold["placement"]["time_local"],
        HARNESS_FIXTURE_LOCAL_TIME
    );
    assert_eq!(
        threshold["placement"]["time_zone"],
        HARNESS_FIXTURE_TIME_ZONE
    );
    let endurance = scheduled
        .iter()
        .find(|item| item["workout"]["name"] == HARNESS_ENDURANCE_NAME)
        .unwrap();
    assert_eq!(endurance["placement"]["date_local"], day_from_today(3));
    assert!(endurance["placement"]["time_local"].is_null());

    let again = app.refresh(&HARNESS).unwrap();
    assert_eq!(
        (again["inserted"].as_u64(), again["unchanged"].as_u64()),
        (Some(0), Some(2)),
        "{again}"
    );
    assert_eq!(app.scheduled_names().len(), 2);
}

#[test]
fn a_revoked_grant_requires_sign_in_and_keeps_cached_workouts() {
    let harness = HarnessStub::start();
    let profile = Profile::new();
    let app = launch(&profile, &harness);
    app.refresh(&HARNESS).unwrap();

    harness.fail_with(Some(UNAUTHORIZED));
    assert_eq!(
        app.refresh(&HARNESS).unwrap_err()["code"],
        "provider_authentication"
    );
    assert_eq!(app.connection("harness")["state"], "needs_sign_in");
    assert!(profile.credential(&HARNESS).is_none());
    assert_eq!(app.scheduled_names().len(), 2);
}

#[test]
fn an_unavailable_harness_is_a_transient_sync_error() {
    let harness = HarnessStub::start();
    let profile = Profile::new();
    let app = launch(&profile, &harness);
    app.refresh(&HARNESS).unwrap();

    harness.fail_with(Some(SERVICE_UNAVAILABLE));
    assert_eq!(
        app.refresh(&HARNESS).unwrap_err()["code"],
        "harness_unavailable"
    );
    let connection = app.connection("harness");
    assert_eq!(connection["state"], "connected");
    assert!(connection["plan_source"]["last_sync_error"].is_string());
    assert!(profile.credential(&HARNESS).is_some());
    assert_eq!(app.scheduled_names().len(), 2);
}
