//! A new rider with nothing connected: an empty data directory and vault.

mod support;

use serde_json::json;
use support::providers::{GarminStub, HarnessStub};
use support::{is_loopback, Origins, Profile, GARMIN, RELEASED_SCHEMA_VERSION};

const DEFAULT_FTP_W: u64 = 200;
const DEFAULT_WEIGHT_KG: f64 = 75.0;

#[test]
fn a_new_rider_sees_defaults_and_no_provider_is_contacted() {
    let garmin = GarminStub::start(Vec::new());
    let harness = HarnessStub::start();
    let profile = Profile::new();
    let app = profile.launch(&Origins {
        garmin: garmin.origin().into(),
        harness: harness.origin().into(),
    });

    assert!(profile.user_version() >= RELEASED_SCHEMA_VERSION);
    let settings = app.ok("get_settings", json!({}));
    assert_eq!(settings["profile"]["ftp"], DEFAULT_FTP_W);
    assert_eq!(settings["profile"]["weight_kg"], DEFAULT_WEIGHT_KG);

    for provider in ["garmin", "harness"] {
        let connection = app.connection(provider);
        assert_eq!(connection["state"], "disconnected", "{provider}");
        assert!(connection["connection_id"].is_null(), "{provider}");
    }
    assert_eq!(app.ok("list_next_up", json!({})), json!([]));
    assert_eq!(app.ok("list_activities", json!({})), json!([]));
    assert_eq!(
        app.error_code("refresh_provider_plans", json!({"connectionId": GARMIN.id})),
        "provider_not_connected"
    );

    assert!(garmin.requests().is_empty());
    assert!(harness.requests().is_empty());
}

#[test]
fn scenario_launches_only_reach_loopback_stubs() {
    let profile = Profile::new();
    let environment = profile.environment(&Origins {
        garmin: support::http::unreachable_origin(),
        harness: support::http::unreachable_origin(),
    });
    let endpoints = &environment.garmin_endpoints;
    for origin in [
        &environment.harness_origin,
        &endpoints.sso_base,
        &endpoints.api_base,
        &endpoints.token_url,
    ] {
        assert!(is_loopback(origin), "{origin} is not a loopback stub");
    }
    assert_ne!(
        environment.harness_origin,
        tp_integrations::harness::PRODUCTION_ORIGIN
    );
    assert_ne!(
        *endpoints,
        tp_integrations::garmin::GarminEndpoints::production()
    );
}
