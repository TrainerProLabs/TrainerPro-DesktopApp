//! A rider upgrading from the last schema before the Intervals.icu removal:
//! the retired provider goes, recorded rides and Garmin receipts stay, and
//! its vault credential is deleted, retrying on a later launch if locked.

mod support;

use serde_json::json;
use support::http::unreachable_origin;
use support::{garmin_tokens, vault, Origins, Profile, GARMIN};

const SCHEMA_V14: &str = include_str!("../../testdata/databases/schema-v14.sql");
const RETIRED_CONNECTION: &str = "icu-connection";
const RETIRED_CREDENTIAL: &str = "intervals_icu:icu-connection";
const RIDE_ID: &str = "ride-1";
const PENDING_CLEANUP: &str =
    "SELECT count(*) FROM settings WHERE key LIKE 'legacy_intervals_icu_credential:%'";

fn offline() -> Origins {
    Origins {
        garmin: unreachable_origin(),
        harness: unreachable_origin(),
    }
}

/// A v14 database holding an Intervals.icu connection with a synced workout,
/// a ride recorded against it, and that ride's Garmin upload receipt.
fn installed_before_the_removal() -> Profile {
    let profile = Profile::new();
    std::fs::create_dir_all(&profile.data_dir).unwrap();
    let conn = rusqlite::Connection::open(profile.database_path()).unwrap();
    conn.execute_batch(SCHEMA_V14).unwrap();
    conn.execute_batch(&format!(
        "INSERT INTO provider_connections(id, provider, external_account_id, time_zone, created_at_unix_ms, updated_at_unix_ms) VALUES ('{RETIRED_CONNECTION}', 'intervals_icu', 'i123', 'Europe/Zurich', 1, 1), ('{garmin}', 'garmin', '{account}', NULL, 1, 1);
         INSERT INTO workout_definitions(id, tpw_json, created_at, updated_at, origin) VALUES ('icu-definition', '{{}}', 1, 1, 'intervals_icu');
         INSERT INTO scheduled_workouts(id, workout_definition_id, scheduled_date_local, created_at_unix_ms, updated_at_unix_ms, provider_connection_id, external_event_id) VALUES ('icu-scheduled', 'icu-definition', '2030-01-01', 1, 1, '{RETIRED_CONNECTION}', 'event-1');
         INSERT INTO activities(id, workout_definition_id, workout_name, started_at_unix_ms, elapsed_s, timer_s, ftp_used_w, final_intensity_multiplier, fit_path, journal_path, completed_pct, icu_activity_id, scheduled_workout_id) VALUES ('{RIDE_ID}', 'icu-definition', 'Synced ride', 1, 30, 30, 200, 1, '/missing.fit', '/missing.jsonl', 100, 'icu-activity', 'icu-scheduled');
         INSERT INTO activity_uploads VALUES ('{RIDE_ID}', '{garmin}', '9001', 2), ('{RIDE_ID}', '{RETIRED_CONNECTION}', 'icu-upload', 2);",
        garmin = GARMIN.id,
        account = GARMIN.account,
    ))
    .unwrap();
    vault::set(
        &profile.credential_service,
        RETIRED_CREDENTIAL,
        "synthetic-key",
    );
    vault::set(
        &profile.credential_service,
        &GARMIN.vault_user(),
        &garmin_tokens().to_string(),
    );
    profile
}

#[test]
fn the_retired_provider_is_removed_and_rides_and_receipts_survive() {
    let profile = installed_before_the_removal();
    let app = profile.launch(&offline());

    assert_eq!(profile.user_version(), {
        let fresh = Profile::new();
        let _ = fresh.launch(&offline());
        fresh.user_version()
    });
    assert_eq!(
        profile.count("SELECT count(*) FROM provider_connections WHERE provider = 'intervals_icu'"),
        0
    );
    assert_eq!(profile.count("SELECT count(*) FROM scheduled_workouts"), 0);

    let activities = app.ok("list_activities", json!({}));
    assert_eq!(activities.as_array().unwrap().len(), 1);
    assert_eq!(activities[0]["id"], RIDE_ID);
    assert!(activities[0]["scheduled_workout_id"].is_null());

    let garmin = app.connection("garmin");
    assert_eq!(garmin["state"], "connected");
    let uploads = garmin["activity_destination"]["uploads"]
        .as_array()
        .unwrap();
    assert_eq!(uploads.len(), 1);
    assert_eq!(uploads[0]["remote_activity_id"], "9001");

    support::eventually("the retired credential is deleted", || {
        vault::get(&profile.credential_service, RETIRED_CREDENTIAL).is_none()
    });
    support::eventually("the cleanup is no longer pending", || {
        profile.count(PENDING_CLEANUP) == 0
    });
}

#[test]
fn a_locked_vault_defers_credential_cleanup_to_a_later_launch() {
    let profile = installed_before_the_removal();
    vault::lock(&profile.credential_service, RETIRED_CREDENTIAL);
    {
        let _app = profile.launch(&offline());
        support::eventually("cleanup tries the locked credential", || {
            vault::attempts(&profile.credential_service, RETIRED_CREDENTIAL) > 0
        });
    }
    assert_eq!(profile.count(PENDING_CLEANUP), 1);
    assert!(vault::get(&profile.credential_service, RETIRED_CREDENTIAL).is_some());

    vault::unlock(&profile.credential_service, RETIRED_CREDENTIAL);
    let _app = profile.launch(&offline());
    support::eventually("the retried cleanup deletes the credential", || {
        vault::get(&profile.credential_service, RETIRED_CREDENTIAL).is_none()
            && profile.count(PENDING_CLEANUP) == 0
    });
}
