//! A connection whose credentials are missing (a new machine, a wiped
//! keychain) or whose credential store fails.

mod support;

use support::providers::{GarminStub, HarnessStub};
use support::{garmin_tokens, harness_tokens, vault, Origins, Profile, GARMIN, HARNESS};

#[test]
fn a_connection_without_stored_credentials_needs_sign_in_without_network() {
    let garmin = GarminStub::start(Vec::new());
    let harness = HarnessStub::start();
    let profile = Profile::new();
    let app = profile.launch(&Origins {
        garmin: garmin.origin().into(),
        harness: harness.origin().into(),
    });
    profile.connect(&GARMIN, serde_json::Value::Null);
    profile.connect(&HARNESS, serde_json::Value::Null);

    for (connection, provider) in [(&GARMIN, "garmin"), (&HARNESS, "harness")] {
        assert_eq!(app.connection(provider)["state"], "needs_sign_in");
        assert_eq!(
            app.refresh(connection).unwrap_err()["code"],
            "provider_authentication"
        );
    }
    assert!(garmin.requests().is_empty());
    assert!(harness.requests().is_empty());
}

#[test]
fn a_failing_credential_store_affects_only_that_provider() {
    let garmin = GarminStub::start(Vec::new());
    let harness = HarnessStub::start();
    let profile = Profile::new();
    let app = profile.launch(&Origins {
        garmin: garmin.origin().into(),
        harness: harness.origin().into(),
    });
    profile.connect(&GARMIN, garmin_tokens());
    profile.connect(&HARNESS, harness_tokens(harness.origin()));
    vault::lock(&profile.credential_service, &GARMIN.vault_user());

    let garmin_view = app.connection("garmin");
    assert_eq!(garmin_view["state"], "unavailable");
    assert_eq!(garmin_view["error"]["code"], "credential_store");
    assert_eq!(app.connection("harness")["state"], "connected");
    app.refresh(&HARNESS).unwrap();
    assert_eq!(
        app.refresh(&GARMIN).unwrap_err()["code"],
        "credential_store"
    );
    assert!(garmin.requests().is_empty());
}
