//! A rider saves an image of a finished ride: the recording behind the image,
//! and the file that lands on disk.

mod support;

use base64::Engine as _;
use serde_json::{json, Value};
use support::{http::unreachable_origin, Launched, Origins, Profile};

const RIDE: &str = "ride";
const PNG: &[u8] = b"\x89PNG\r\n\x1a\nimage";

/// 2 s at 150 W, a 60 s pause, then 2 s at 280 W without a heart-rate reading
/// in the final second.
const JOURNAL: &str = r#"{"h":{"workout_session_id":"ride","workout_definition_id":"workout","workout_definition_snapshot_json":"{}","started_unix_ms":1767225600000,"workout_name":"Threshold","ftp_w":300,"weight_kg":75.0,"app_ver":"0.2.1"}}
{"e":{"t_ms":0,"kind":"start"}}
{"s":{"t_ms":0,"power_w":148,"cadence_rpm":80,"heart_rate_bpm":100,"target_power_w":150}}
{"s":{"t_ms":1000,"power_w":152,"cadence_rpm":82,"heart_rate_bpm":102,"target_power_w":150}}
{"e":{"t_ms":2000,"kind":"workout_segment_end","segment_index":0}}
{"e":{"t_ms":2000,"kind":"pause"}}
{"e":{"t_ms":62000,"kind":"resume"}}
{"s":{"t_ms":62000,"power_w":278,"cadence_rpm":90,"heart_rate_bpm":120,"target_power_w":279}}
{"s":{"t_ms":63000,"power_w":280,"cadence_rpm":92,"target_power_w":279}}
{"e":{"t_ms":64000,"kind":"end"}}
"#;

fn launch(profile: &Profile) -> Launched {
    profile.launch(&Origins {
        garmin: unreachable_origin(),
        harness: unreachable_origin(),
    })
}

#[test]
fn a_recording_is_read_on_the_ride_clock() {
    let profile = Profile::new();
    let app = launch(&profile);
    profile.record_activity(RIDE, "Threshold");
    std::fs::write(profile.data_dir.join("ride.jsonl"), JOURNAL).unwrap();

    let recording = app.ok("get_activity_recording", json!({"id": RIDE}));

    assert_eq!(recording["ftp_w"], 300);
    assert_eq!(recording["average_cadence_rpm"], 86);
    assert_eq!(
        recording["segments"],
        json!([
            {"timer_start_s": 0.0, "timer_duration_s": 2.0},
            {"timer_start_s": 2.0, "timer_duration_s": 2.0},
        ])
    );
    let samples = recording["samples"].as_array().unwrap();
    let clock: Vec<_> = samples.iter().map(|s| s["timer_s"].clone()).collect();
    assert_eq!(clock, [json!(0.0), json!(1.0), json!(2.0), json!(3.0)]);
    assert_eq!(samples[3]["power_w"], 280);
    assert_eq!(samples[3]["target_power_w"], 279);
    assert_eq!(samples[3]["heart_rate_bpm"], Value::Null);
}

#[test]
fn a_missing_activity_or_journal_is_reported() {
    let profile = Profile::new();
    let app = launch(&profile);
    assert_eq!(
        app.error_code("get_activity_recording", json!({"id": RIDE})),
        "not_found"
    );
    profile.record_activity(RIDE, "Threshold");
    assert_eq!(
        app.error_code("get_activity_recording", json!({"id": RIDE})),
        "io"
    );
}

#[test]
fn the_image_is_written_where_the_rider_chose_and_only_if_it_is_a_png() {
    let profile = Profile::new();
    let app = launch(&profile);
    let encode = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);
    let dest = profile.data_dir.join("Entraînement.png");
    let dest_path = dest.to_string_lossy();

    for rejected in [encode(b"not an image"), "%%%".to_owned()] {
        assert_eq!(
            app.error_code(
                "save_ride_image",
                json!({"destPath": dest_path, "pngBase64": rejected})
            ),
            "invalid_image"
        );
        assert!(!dest.exists());
    }

    app.ok(
        "save_ride_image",
        json!({"destPath": dest_path, "pngBase64": encode(PNG)}),
    );
    assert_eq!(std::fs::read(&dest).unwrap(), PNG);
}

/// Rides on the simulators, as CI's coverage step does.
#[cfg(feature = "simulator")]
#[test]
fn a_ride_just_finished_can_be_read_back_without_its_pause() {
    const PAUSED_FOR: std::time::Duration = std::time::Duration::from_millis(1_500);
    const ROUNDING_S: f64 = 1.0;

    let profile = Profile::new();
    let app = launch(&profile);
    app.connect_simulators();
    let workout_id = app.import_workout(support::ride::SHORT_RIDE);
    app.ok(
        "load_workout",
        json!({"id": workout_id, "scheduledWorkoutId": null}),
    );
    app.ok("start_ride", json!({}));
    app.wait_for_ride_s(1);
    app.ok("pause_ride", json!({}));
    app.wait_for_phase("paused");
    std::thread::sleep(PAUSED_FOR);
    app.ok("resume_ride", json!({}));
    app.wait_for_ride_s(support::ride::SHORT_RIDE_DURATION_S - 1);
    let summary = app.ok("end_ride", json!({}));

    let recording = app.ok(
        "get_activity_recording",
        json!({"id": summary["activity_id"]}),
    );

    let segments = recording["segments"].as_array().unwrap();
    assert_eq!(segments.len(), 2, "both steps were ridden: {recording}");
    let ridden_s: f64 = segments
        .iter()
        .map(|s| s["timer_duration_s"].as_f64().unwrap())
        .sum();
    let timer_s = summary["timer_s"].as_f64().unwrap();
    assert!((ridden_s - timer_s).abs() <= ROUNDING_S, "{recording}");
    let samples = recording["samples"].as_array().unwrap();
    assert!(samples
        .iter()
        .all(|s| s["timer_s"].as_f64().unwrap() <= ridden_s));
    assert!(samples.iter().any(|s| s["power_w"].is_number()));
    assert!(samples.iter().any(|s| s["heart_rate_bpm"].is_number()));
}
