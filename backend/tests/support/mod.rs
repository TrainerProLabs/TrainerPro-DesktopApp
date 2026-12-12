//! Scenario harness: TrainerPro's real commands on Tauri's mock runtime, with
//! loopback provider stubs, an in-memory credential vault and a temporary
//! data directory. Nothing here reaches a non-loopback host.

// Each scenario binary uses a different part of the harness.
#![allow(dead_code)]

pub mod http;
pub mod providers;
#[cfg(feature = "simulator")]
pub mod ride;
pub mod vault;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{mock_builder, mock_context, noop_assets, MockRuntime, INVOKE_KEY};
use tauri::webview::InvokeRequest;
use tauri::{App, Listener, WebviewWindow, WebviewWindowBuilder};
use tp_app::AppEnvironment;
use tp_integrations::garmin::GarminEndpoints;

const DATABASE_FILE_NAME: &str = "trainerpro.sqlite3";
const IPC_URL: &str = "tauri://localhost";
/// The schema TrainerPro v0.2.1 ships; a fresh install must be at least this new.
pub const RELEASED_SCHEMA_VERSION: i64 = 15;
/// Access tokens seeded as a completed sign-in leaves them: valid well past the test.
const TOKEN_VALID_UNTIL_UNIX_S: u64 = 4_102_444_800;
const EXPIRED_TOKEN_UNIX_S: u64 = 0;
const EVENTUALLY_TIMEOUT: Duration = Duration::from_secs(10);
const EVENTUALLY_POLL: Duration = Duration::from_millis(20);
const CYCLING_FIT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../testdata/fit/cycling.fit");

/// Where a launch points each provider.
pub struct Origins {
    pub garmin: String,
    pub harness: String,
}

/// One rider's installation: a data directory and an OS vault service that
/// persist across launches and are removed when the profile is dropped.
pub struct Profile {
    pub data_dir: PathBuf,
    pub credential_service: String,
}

impl Profile {
    pub fn new() -> Self {
        vault::install();
        let id = uuid::Uuid::new_v4();
        Self {
            data_dir: std::env::temp_dir().join(format!("trainerpro-scenario-{id}")),
            credential_service: format!("trainerpro-scenario-{id}.provider-credentials"),
        }
    }

    pub fn database_path(&self) -> PathBuf {
        self.data_dir.join(DATABASE_FILE_NAME)
    }

    pub fn environment(&self, origins: &Origins) -> AppEnvironment {
        AppEnvironment {
            data_dir: self.data_dir.clone(),
            credential_service: self.credential_service.clone(),
            harness_origin: origins.harness.clone(),
            garmin_endpoints: GarminEndpoints {
                sso_base: origins.garmin.clone(),
                api_base: origins.garmin.clone(),
                token_url: format!("{}{}", origins.garmin, providers::GARMIN_TOKEN_PATH),
            },
        }
    }

    pub fn launch(&self, origins: &Origins) -> Launched {
        let app = tp_app::register(mock_builder())
            .build(mock_context(noop_assets()))
            .expect("build mock application");
        tp_app::manage_state(app.handle(), self.environment(origins)).expect("manage state");
        let webview = WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .expect("build mock webview");
        Launched { app, webview }
    }

    /// A second connection to the application's database, for seeding and
    /// for checking what persisted. The application keeps its own open.
    pub fn db(&self) -> rusqlite::Connection {
        let conn = rusqlite::Connection::open(self.database_path()).expect("open database");
        conn.pragma_update(None, "foreign_keys", "ON").unwrap();
        conn
    }

    /// The provider connection row and vault entry a completed sign-in leaves.
    pub fn connect(&self, connection: &Connection, tokens: Value) {
        self.db()
            .execute(
                "INSERT INTO provider_connections(id, provider, external_account_id, created_at_unix_ms, updated_at_unix_ms) VALUES (?1, ?2, ?3, 1, 1)",
                [connection.id, connection.provider, connection.account],
            )
            .expect("seed provider connection");
        if !tokens.is_null() {
            vault::set(
                &self.credential_service,
                &connection.vault_user(),
                &tokens.to_string(),
            );
        }
    }

    pub fn credential(&self, connection: &Connection) -> Option<String> {
        vault::get(&self.credential_service, &connection.vault_user())
    }

    /// A finished ride with its FIT file, as the player records it.
    pub fn record_activity(&self, id: &str, workout_name: &str) {
        let fit_path = self.data_dir.join(format!("{id}.fit"));
        std::fs::copy(CYCLING_FIT, &fit_path).expect("copy FIT fixture");
        let snapshot = json!({
            "format": "WorkoutSpec", "version": 1, "title": workout_name,
            "description": "Synthetic recorded ride",
            "prescription": {"sport": "cycling", "steps": [
                {"type": "steady", "duration_seconds": 600, "power": {"type": "percent_ftp", "percent": 60}}
            ]}
        });
        self.db()
            .execute(
                "INSERT INTO activities(id, workout_name, started_at_unix_ms, elapsed_s, timer_s, ftp_used_w, final_intensity_multiplier, fit_path, journal_path, completed_pct, workout_definition_snapshot_json) VALUES (?1, ?2, 1767225600000, 10, 10, 200, 1, ?3, ?4, 100, ?5)",
                rusqlite::params![
                    id,
                    workout_name,
                    fit_path.to_string_lossy(),
                    self.data_dir.join(format!("{id}.jsonl")).to_string_lossy(),
                    snapshot.to_string()
                ],
            )
            .expect("seed activity");
    }

    pub fn user_version(&self) -> i64 {
        self.db()
            .query_row("SELECT user_version FROM pragma_user_version", [], |row| {
                row.get(0)
            })
            .unwrap()
    }

    pub fn count(&self, sql: &str) -> i64 {
        self.db().query_row(sql, [], |row| row.get(0)).unwrap()
    }
}

impl Drop for Profile {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.data_dir);
    }
}

/// A provider account as the scenarios seed it.
pub struct Connection {
    pub id: &'static str,
    pub provider: &'static str,
    pub account: &'static str,
}

impl Connection {
    pub fn vault_user(&self) -> String {
        format!("{}:{}", self.provider, self.id)
    }
}

pub const GARMIN: Connection = Connection {
    id: "garmin-connection",
    provider: "garmin",
    account: "1001",
};

pub const HARNESS: Connection = Connection {
    id: "harness-connection",
    provider: "harness",
    account: "athlete-subject",
};

pub fn garmin_tokens() -> Value {
    json!({
        "access_token": "garmin-access",
        "refresh_token": "garmin-refresh",
        "client_id": "synthetic-client",
        "expires_at_unix_s": TOKEN_VALID_UNTIL_UNIX_S,
    })
}

pub fn expired_garmin_tokens() -> Value {
    let mut tokens = garmin_tokens();
    tokens["expires_at_unix_s"] = json!(EXPIRED_TOKEN_UNIX_S);
    tokens
}

pub fn harness_tokens(origin: &str) -> Value {
    json!({
        "access_token": "access-1",
        "refresh_token": "refresh-1",
        "token_endpoint": format!("{origin}{}", providers::HARNESS_TOKEN_PATH),
        "expires_at_unix_s": TOKEN_VALID_UNTIL_UNIX_S,
    })
}

pub struct Launched {
    app: App<MockRuntime>,
    webview: WebviewWindow<MockRuntime>,
}

impl Launched {
    /// Invoke a command by its IPC name with the frontend's camelCase arguments.
    pub fn invoke(&self, command: &str, args: Value) -> Result<Value, Value> {
        tauri::test::get_ipc_response(
            &self.webview,
            InvokeRequest {
                cmd: command.into(),
                callback: CallbackFn(0),
                error: CallbackFn(1),
                url: IPC_URL.parse().unwrap(),
                body: InvokeBody::Json(args),
                headers: Default::default(),
                invoke_key: INVOKE_KEY.into(),
            },
        )
        .map(|body| body.deserialize::<Value>().unwrap())
    }

    pub fn ok(&self, command: &str, args: Value) -> Value {
        self.invoke(command, args)
            .unwrap_or_else(|error| panic!("{command} failed: {error}"))
    }

    /// The `code` of the `AppError` a command rejected with.
    pub fn error_code(&self, command: &str, args: Value) -> String {
        let error = self
            .invoke(command, args)
            .expect_err(&format!("{command} should fail"));
        error["code"].as_str().unwrap_or_default().to_owned()
    }

    pub fn connection(&self, provider: &str) -> Value {
        self.ok("list_provider_connections", json!({}))
            .as_array()
            .unwrap()
            .iter()
            .find(|connection| connection["provider"]["id"] == provider)
            .cloned()
            .unwrap_or_else(|| panic!("{provider} is missing from Connections"))
    }

    pub fn refresh(&self, connection: &Connection) -> Result<Value, Value> {
        self.invoke(
            "refresh_provider_plans",
            json!({"connectionId": connection.id}),
        )
    }

    /// Start recording an event's payloads. Subscribe before the action whose
    /// effect the scenario asserts, so the transition cannot be missed.
    pub fn record_events(&self, event: &str) -> Events {
        let payloads = Arc::new(Mutex::new(Vec::new()));
        let sink = payloads.clone();
        self.app.listen_any(event, move |event| {
            let payload = serde_json::from_str(event.payload()).unwrap_or(Value::Null);
            sink.lock().unwrap().push(payload);
        });
        Events(payloads)
    }

    /// Names of the scheduled Next Up items, in display order.
    pub fn scheduled_names(&self) -> Vec<String> {
        self.ok("list_next_up", json!({}))
            .as_array()
            .unwrap()
            .iter()
            .filter(|item| item["kind"] == "scheduled")
            .map(|item| item["workout"]["name"].as_str().unwrap().to_owned())
            .collect()
    }
}

/// Payloads of one event, in emission order.
#[derive(Clone)]
pub struct Events(Arc<Mutex<Vec<Value>>>);

impl Events {
    pub fn snapshot(&self) -> Vec<Value> {
        self.0.lock().unwrap().clone()
    }

    pub fn any(&self, predicate: impl Fn(&Value) -> bool) -> bool {
        self.0.lock().unwrap().iter().any(predicate)
    }
}

/// Poll until a background effect lands, failing after a bounded wait.
pub fn eventually(description: &str, condition: impl Fn() -> bool) {
    let started = Instant::now();
    while !condition() {
        assert!(
            started.elapsed() < EVENTUALLY_TIMEOUT,
            "timed out waiting until {description}"
        );
        std::thread::sleep(EVENTUALLY_POLL);
    }
}

pub fn is_loopback(origin: &str) -> bool {
    reqwest::Url::parse(origin)
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
        .is_some_and(|host| host == "127.0.0.1")
}
