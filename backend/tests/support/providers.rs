//! Garmin and Harness stand-ins that serve the committed contract fixtures.
//! Dates are placed relative to today so each sync window always covers them.

use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use super::http::{
    Request, Response, Stub, BAD_REQUEST, NOT_FOUND, OK, SERVICE_UNAVAILABLE, UNAUTHORIZED,
};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../testdata/providers");

pub const GARMIN_SCHEDULE_PATH: &str = "/workout-service/schedule/workoutScheduleByPeriod";
pub const GARMIN_TOKEN_PATH: &str = "/token";
pub const GARMIN_UPLOAD_PATH: &str = "/upload-service/upload";
/// `internalId` in `garmin/upload-accepted.json`.
pub const GARMIN_UPLOADED_ACTIVITY_ID: &str = "9001";
pub const HARNESS_SCHEDULE_PATH: &str = "/api/v1/scheduled-workouts";
pub const HARNESS_TOKEN_PATH: &str = "/oidc/token";

/// Garmin workout definitions served by ID, from `testdata/providers/garmin/`.
pub const GARMIN_CYCLING_WORKOUT: u64 = 41;
pub const GARMIN_HARNESS_DELIVERY_WORKOUT: u64 = 42;
pub const GARMIN_HEART_RATE_WORKOUT: u64 = 43;
pub const GARMIN_SHORT_RIDE_WORKOUT: u64 = 44;

pub const GARMIN_CYCLING_NAME: &str = "Synthetic Garmin cycling";
pub const GARMIN_HARNESS_DELIVERY_NAME: &str = "Synthetic Harness delivery";
pub const HARNESS_THRESHOLD_NAME: &str = "Synthetic threshold builder";
pub const HARNESS_ENDURANCE_NAME: &str = "Synthetic endurance";

/// The Harness fixtures place their window on these dates; the stub moves
/// `FIXTURE_FIRST_DAY` to today and every other fixture date with it.
const HARNESS_FIXTURE_FIRST_DAY: &str = "2030-01-01";
const HARNESS_FIXTURE_DATE: &str = r"2030-01-0(\d)";

fn fixture(path: &str) -> String {
    std::fs::read_to_string(format!("{FIXTURES}/{path}"))
        .unwrap_or_else(|error| panic!("read fixture {path}: {error}"))
}

pub fn today() -> chrono::NaiveDate {
    chrono::Local::now().date_naive()
}

pub fn day_from_today(days: i64) -> String {
    (today() + chrono::Duration::days(days)).to_string()
}

/// One Garmin calendar entry: a scheduled occurrence of a workout definition.
#[derive(Clone, Copy)]
pub struct GarminOccurrence {
    pub schedule_id: u64,
    pub workout_id: u64,
    pub days_from_today: i64,
}

pub struct GarminStub {
    stub: Stub,
    failure_status: Arc<Mutex<Option<u16>>>,
}

impl GarminStub {
    pub fn start(calendar: Vec<GarminOccurrence>) -> Self {
        let failure_status = Arc::new(Mutex::new(None));
        let failing = failure_status.clone();
        let stub = Stub::start(move |request| {
            if let Some(status) = *failing.lock().unwrap() {
                return Response::json(status, "{}");
            }
            garmin(request, &calendar)
        });
        Self {
            stub,
            failure_status,
        }
    }

    pub fn origin(&self) -> &str {
        &self.stub.origin
    }

    /// Answer every request with this status until cleared.
    pub fn fail_with(&self, status: Option<u16>) {
        *self.failure_status.lock().unwrap() = status;
    }

    pub fn requests(&self) -> Vec<Request> {
        self.stub.requests()
    }

    pub fn requests_to(&self, path: &str) -> Vec<Request> {
        self.stub.requests_to(path)
    }
}

fn garmin(request: &Request, calendar: &[GarminOccurrence]) -> Response {
    let workout_prefix = "/workout-service/workout/";
    match (request.method.as_str(), request.path.as_str()) {
        ("GET", GARMIN_SCHEDULE_PATH) => {
            let entries: Vec<Value> = calendar
                .iter()
                .map(|entry| {
                    json!({
                        "workoutScheduleId": entry.schedule_id,
                        "calendarDate": day_from_today(entry.days_from_today),
                        "workout": {"workoutId": entry.workout_id},
                    })
                })
                .collect();
            Response::json(OK, Value::Array(entries).to_string())
        }
        ("GET", path) if path.starts_with(workout_prefix) => {
            let name = match path[workout_prefix.len()..].parse::<u64>() {
                Ok(GARMIN_CYCLING_WORKOUT) => "scheduled-cycling.json",
                Ok(GARMIN_HARNESS_DELIVERY_WORKOUT) => "scheduled-harness-delivery.json",
                Ok(GARMIN_HEART_RATE_WORKOUT) => "scheduled-unsupported-hr.json",
                Ok(GARMIN_SHORT_RIDE_WORKOUT) => "scheduled-short-ride.json",
                _ => return Response::json(NOT_FOUND, "{}"),
            };
            Response::json(OK, fixture(&format!("garmin/{name}")))
        }
        // Scenarios only refresh to prove a rejected refresh token needs sign-in.
        ("POST", GARMIN_TOKEN_PATH) => Response::json(BAD_REQUEST, r#"{"error":"invalid_grant"}"#),
        ("POST", GARMIN_UPLOAD_PATH) => Response::json(OK, fixture("garmin/upload-accepted.json")),
        ("PUT", path)
            if path == format!("/activity-service/activity/{GARMIN_UPLOADED_ACTIVITY_ID}") =>
        {
            Response::json(OK, "")
        }
        _ => Response::json(NOT_FOUND, "{}"),
    }
}

pub struct HarnessStub {
    stub: Stub,
    failure_status: Arc<Mutex<Option<u16>>>,
}

impl HarnessStub {
    pub fn start() -> Self {
        let failure_status = Arc::new(Mutex::new(None));
        let failing = failure_status.clone();
        let stub = Stub::start(move |request| {
            if let Some(status) = *failing.lock().unwrap() {
                let body = match status {
                    UNAUTHORIZED => fixture("harness/error-unauthorized.json"),
                    SERVICE_UNAVAILABLE => fixture("harness/error-unavailable.json"),
                    _ => "{}".into(),
                };
                return Response::json(status, body);
            }
            harness(request)
        });
        Self {
            stub,
            failure_status,
        }
    }

    pub fn origin(&self) -> &str {
        &self.stub.origin
    }

    pub fn fail_with(&self, status: Option<u16>) {
        *self.failure_status.lock().unwrap() = status;
    }

    pub fn requests(&self) -> Vec<Request> {
        self.stub.requests()
    }

    pub fn requests_to(&self, path: &str) -> Vec<Request> {
        self.stub.requests_to(path)
    }
}

fn harness(request: &Request) -> Response {
    match (request.method.as_str(), request.path.as_str()) {
        ("GET", HARNESS_SCHEDULE_PATH) => {
            let page = if request.query.contains_key("after") {
                "harness/scheduled-workouts-page-2.json"
            } else {
                "harness/scheduled-workouts-page-1.json"
            };
            Response::json(OK, relative_to_today(&fixture(page)))
        }
        ("POST", HARNESS_TOKEN_PATH) => Response::json(BAD_REQUEST, r#"{"error":"invalid_grant"}"#),
        _ => Response::json(NOT_FOUND, "{}"),
    }
}

fn relative_to_today(body: &str) -> String {
    let first_day =
        chrono::NaiveDate::parse_from_str(HARNESS_FIXTURE_FIRST_DAY, "%Y-%m-%d").unwrap();
    regex::Regex::new(HARNESS_FIXTURE_DATE)
        .unwrap()
        .replace_all(body, |captures: &regex::Captures| {
            let fixture_day = chrono::NaiveDate::parse_from_str(&captures[0], "%Y-%m-%d").unwrap();
            day_from_today((fixture_day - first_day).num_days())
        })
        .into_owned()
}
