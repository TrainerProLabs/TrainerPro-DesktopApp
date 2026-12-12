//! Device management on the simulators: discovery, saving and reconnecting
//! devices, the controller source, and forgetting a device.
//!
//! Runs only with `--features simulator`. Physical BLE discovery, startup
//! reconnect and recovery remain manual hardware gates.
#![cfg(feature = "simulator")]

mod support;

use serde_json::{json, Value};
use support::http::unreachable_origin;
use support::ride::{SIM_CONTROLLER, SIM_HRM, SIM_TRAINER};
use support::{eventually, Launched, Origins, Profile};

const SIMULATED_DEVICES: usize = 3;
/// Longer than the production startup-reconnect delay (1.5 s) plus its work,
/// so a wrongly auto-connected simulator would show by then.
const STARTUP_RECONNECT_SETTLE: std::time::Duration = std::time::Duration::from_secs(3);

fn offline() -> Origins {
    Origins {
        garmin: unreachable_origin(),
        harness: unreachable_origin(),
    }
}

fn slot(app: &Launched, role: &str) -> Value {
    app.ok("get_device_state", json!({}))
        .as_array()
        .unwrap()
        .iter()
        .find(|slot| slot["role"] == role)
        .cloned()
        .unwrap()
}

#[test]
fn a_scan_offers_every_simulated_device_then_finishes() {
    let profile = Profile::new();
    let app = profile.launch(&offline());
    let results = app.record_events("scan_result");
    let done = app.record_events("scan_done");

    app.ok("start_scan", json!({}));
    eventually("the scan finishes", || !done.snapshot().is_empty());
    let offered: Vec<Value> = results.snapshot();
    assert_eq!(offered.len(), SIMULATED_DEVICES, "{offered:?}");
    for (role, platform_id) in [
        ("trainer", SIM_TRAINER),
        ("hrm", SIM_HRM),
        ("controller", SIM_CONTROLLER),
    ] {
        assert!(
            offered
                .iter()
                .any(|r| r["role"] == role && r["platform_id"] == platform_id),
            "{role} missing from {offered:?}"
        );
    }
}

#[test]
fn saved_devices_reconnect_after_disconnect_and_are_gone_once_forgotten() {
    let profile = Profile::new();
    let app = profile.launch(&offline());
    app.connect_simulators();
    assert_eq!(slot(&app, "trainer")["saved_platform_id"], SIM_TRAINER);

    // Subscribe before each transition so the stream cannot miss it.
    let device_status = app.record_events("device_status");
    app.ok("disconnect_device", json!({"role": "trainer"}));
    eventually("the trainer reports disconnected", || {
        device_status.any(|s| s["role"] == "trainer" && s["status"] == "disconnected")
    });
    assert_eq!(slot(&app, "trainer")["connected"], false);
    assert_eq!(
        slot(&app, "trainer")["saved_platform_id"],
        SIM_TRAINER,
        "disconnecting keeps the saved device"
    );

    // Connecting the saved device again resumes it rather than re-saving.
    app.ok(
        "connect_device",
        json!({"role": "trainer", "platformId": SIM_TRAINER, "name": null}),
    );
    eventually("the saved trainer reconnects", || {
        slot(&app, "trainer")["connected"] == true
    });

    app.ok("forget_device", json!({"role": "hrm"}));
    let hrm = slot(&app, "hrm");
    assert_eq!(hrm["connected"], false, "{hrm}");
    assert_eq!(hrm["saved_platform_id"], Value::Null, "{hrm}");
}

#[test]
fn a_paired_controller_replaces_trainer_controls_until_forgotten() {
    let profile = Profile::new();
    let app = profile.launch(&offline());
    assert_eq!(
        slot(&app, "controller")["controller_source"],
        "trainer_controls"
    );

    app.ok(
        "connect_device",
        json!({"role": "controller", "platformId": SIM_CONTROLLER, "name": null}),
    );
    eventually("the paired controller connects", || {
        let controller = slot(&app, "controller");
        controller["connected"] == true && controller["controller_source"] == "paired_controller"
    });

    app.ok("set_controller_source", json!({"source": "disabled"}));
    eventually("controls are disabled", || {
        slot(&app, "controller")["controller_source"] == "disabled"
    });
    app.ok(
        "set_controller_source",
        json!({"source": "trainer_controls"}),
    );
    eventually("trainer controls are back", || {
        slot(&app, "controller")["controller_source"] == "trainer_controls"
    });

    app.ok("forget_device", json!({"role": "controller"}));
    assert_eq!(slot(&app, "controller")["saved_platform_id"], Value::Null);
}

#[test]
fn saved_simulators_stay_disconnected_after_a_restart() {
    let profile = Profile::new();
    profile.launch(&offline()).connect_simulators();

    let app = profile.launch(&offline());
    std::thread::sleep(STARTUP_RECONNECT_SETTLE);
    for (role, platform_id) in [("trainer", SIM_TRAINER), ("hrm", SIM_HRM)] {
        let saved = slot(&app, role);
        assert_eq!(saved["saved_platform_id"], platform_id, "{saved}");
        assert_eq!(
            saved["connected"], false,
            "simulators are a QA choice and never auto-connect: {saved}"
        );
    }
}
