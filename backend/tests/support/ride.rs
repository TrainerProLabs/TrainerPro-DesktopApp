//! Riding through the real player commands with the simulated trainer and
//! heart-rate monitor (`--features simulator`), as the Devices screen and
//! Player drive them.

use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::{eventually, Launched};

pub const SIM_TRAINER: &str = "sim-trainer";
pub const SIM_HRM: &str = "sim-hrm";
pub const SIM_CONTROLLER: &str = "sim-controller";
/// Two steady 3-second steps, imported as a rider imports a ZWO file.
pub const SHORT_RIDE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../testdata/workouts/short-ride.zwo"
);
pub const SHORT_RIDE_DURATION_S: u64 = 6;
/// Three 45-second steps at 100, 75 and 88 rpm, for a simulated trainer that
/// pedals at about 88 rpm.
pub const CADENCE_NAG_RIDE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../testdata/workouts/cadence-nag.zwo"
);
/// A short ride finishes in its duration plus scheduling slack.
const RIDE_TIMEOUT: Duration = Duration::from_secs(SHORT_RIDE_DURATION_S * 4);
const PLAYER_POLL: Duration = Duration::from_millis(50);

impl Launched {
    pub fn connect_simulators(&self) {
        for (role, platform_id) in [("trainer", SIM_TRAINER), ("hrm", SIM_HRM)] {
            self.ok(
                "connect_device",
                json!({"role": role, "platformId": platform_id, "name": null}),
            );
        }
        eventually("both simulators report connected", || {
            let slots = self.ok("get_device_state", json!({}));
            ["trainer", "hrm"].iter().all(|role| {
                slots
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|slot| slot["role"] == *role && slot["connected"] == true)
            })
        });
    }

    /// Import a workout file through the Library import and return its ID.
    pub fn import_workout(&self, path: &str) -> String {
        let imported = self.ok("import_workout", json!({"path": path}));
        imported["summary"]["id"].as_str().unwrap().to_owned()
    }

    pub fn player_state(&self) -> Value {
        self.ok("get_player_state", json!({}))
    }

    /// Wait until the player reaches `phase`, returning that state.
    pub fn wait_for_phase(&self, phase: &str) -> Value {
        let started = Instant::now();
        loop {
            let state = self.player_state();
            if state["phase"] == phase {
                return state;
            }
            assert!(
                started.elapsed() < RIDE_TIMEOUT,
                "player never reached {phase}; last state {state}"
            );
            std::thread::sleep(PLAYER_POLL);
        }
    }

    /// Wait until the ride has accumulated `seconds` of riding time.
    pub fn wait_for_ride_s(&self, seconds: u64) -> Value {
        let started = Instant::now();
        loop {
            let state = self.player_state();
            if state["ride_s"].as_u64().unwrap_or_default() >= seconds {
                return state;
            }
            assert!(
                started.elapsed() < RIDE_TIMEOUT,
                "ride never reached {seconds} s; last state {state}"
            );
            std::thread::sleep(PLAYER_POLL);
        }
    }

    pub fn activities(&self) -> Vec<Value> {
        self.ok("list_activities", json!({}))
            .as_array()
            .unwrap()
            .clone()
    }
}
