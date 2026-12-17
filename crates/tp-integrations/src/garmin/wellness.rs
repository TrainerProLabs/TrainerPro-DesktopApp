//! Read-only wellness resources for the account identified by the supplied tokens.
use super::{
    bounded_response, native_headers, validate_calendar_date, GarminClient, GarminError, Tokens,
    MAX_JSON_BYTES,
};
use reqwest::{RequestBuilder, StatusCode};
use serde_json::Value;

/// Garmin Connect calendar resources. Dates are the provider's dates, not UTC buckets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WellnessResource {
    /// Includes resting heart rate, stress and Body Battery when recorded.
    DailySummary,
    /// Nightly sleep, including any available stage and respiration data.
    Sleep,
    /// Garmin's HRV measurements and status, with no conversion between HRV methods.
    Hrv,
    /// Waking and sleeping respiration, independent of the sleep summary.
    Respiration,
    /// All available assessments, including intraday recalculations.
    TrainingReadiness,
}

const MAX_SLEEP_STATS_DAYS: i64 = 28;
const HRV_PATH: &str = "/hrv-service/hrv";
const READINESS_PATH: &str = "/metrics-service/metrics/trainingreadiness";

impl GarminClient {
    /// Fetch one Garmin calendar day (YYYY-MM-DD). Sleep, HRV and respiration use
    /// the detail resources. DailySummary uses the same envelope as a one-day range.
    ///
    /// Returns the original JSON bytes, including sparse or null data. Only HTTP
    /// 204 yields None. The caller owns storage and metric interpretation.
    pub async fn read_wellness_day(
        &self,
        tokens: &Tokens,
        resource: WellnessResource,
        date: &str,
    ) -> Result<Option<Vec<u8>>, GarminError> {
        validate_calendar_date(date)?;
        let base = &self.api_base;
        let request = match resource {
            WellnessResource::DailySummary => {
                return self.read_wellness_range(tokens, resource, date, date).await;
            }
            WellnessResource::Sleep => self
                .http
                .get(format!("{base}/sleep-service/sleep/dailySleepData"))
                .query(&[("date", date)]),
            WellnessResource::Hrv => self.http.get(format!("{base}{HRV_PATH}/{date}")),
            WellnessResource::Respiration => self.http.get(format!(
                "{base}/wellness-service/wellness/daily/respiration/{date}"
            )),
            WellnessResource::TrainingReadiness => {
                self.http.get(format!("{base}{READINESS_PATH}/{date}"))
            }
        };
        let valid_detail = |row: &Value| row.is_null() || valid_date(row, date, date);
        read_json(request, tokens, |body| match (resource, body) {
            (WellnessResource::Sleep, _) => body.get("dailySleepDTO").is_some_and(valid_detail),
            (WellnessResource::Hrv, _) => body.get("hrvSummary").is_some_and(valid_detail),
            (WellnessResource::TrainingReadiness, Value::Array(_)) => valid_rows(body, date, date),
            // A day without a readiness assessment can be an empty object.
            (WellnessResource::TrainingReadiness, Value::Object(map)) if map.is_empty() => true,
            _ => valid_date(body, date, date),
        })
        .await
    }

    /// Fetch one inclusive range of Garmin calendar dates in a single request.
    /// Sleep statistics support at most 28 days per call. Callers split larger
    /// windows and decide how to handle missing dates. No rows are synthesized,
    /// deduplicated or sorted. The return contract matches [Self::read_wellness_day].
    pub async fn read_wellness_range(
        &self,
        tokens: &Tokens,
        resource: WellnessResource,
        start_date: &str,
        end_date: &str,
    ) -> Result<Option<Vec<u8>>, GarminError> {
        let start = validate_calendar_date(start_date)?;
        let end = validate_calendar_date(end_date)?;
        if end < start
            || (resource == WellnessResource::Sleep
                && (end - start).num_days() >= MAX_SLEEP_STATS_DAYS)
        {
            return Err(GarminError::InvalidRequest);
        }
        let base = &self.api_base;
        let range = format!("{start_date}/{end_date}");
        let (request, field) = match resource {
            WellnessResource::DailySummary => (
                self.http
                    .get(format!("{base}/usersummary-service/v2/dailysummaries"))
                    .query(&[("startDate", start_date), ("endDate", end_date)]),
                Some("data"),
            ),
            WellnessResource::Sleep => (
                self.http
                    .get(format!("{base}/sleep-service/stats/sleep/daily/{range}")),
                Some("individualStats"),
            ),
            WellnessResource::Hrv => (
                self.http.get(format!("{base}{HRV_PATH}/daily/{range}")),
                Some("hrvSummaries"),
            ),
            WellnessResource::Respiration => (
                self.http.get(format!(
                    "{base}/usersummary-service/stats/respiration/daily/{range}"
                )),
                None,
            ),
            WellnessResource::TrainingReadiness => (
                self.http.get(format!("{base}{READINESS_PATH}/{range}")),
                None,
            ),
        };
        read_json(request, tokens, |body| {
            let rows = match field {
                Some(key) => &body[key],
                None => body,
            };
            valid_rows(rows, start_date, end_date)
        })
        .await
    }
}

fn valid_rows(rows: &Value, start: &str, end: &str) -> bool {
    rows.as_array()
        .is_some_and(|items| items.iter().all(|row| valid_date(row, start, end)))
}

fn valid_date(row: &Value, start: &str, end: &str) -> bool {
    row["calendarDate"]
        .as_str()
        .is_some_and(|date| start <= date && date <= end && validate_calendar_date(date).is_ok())
}

async fn read_json(
    request: RequestBuilder,
    tokens: &Tokens,
    valid: impl FnOnce(&Value) -> bool,
) -> Result<Option<Vec<u8>>, GarminError> {
    let response = native_headers(request)
        .bearer_auth(&tokens.access_token)
        .send()
        .await
        .map_err(|_| GarminError::Network)?;
    match response.status() {
        StatusCode::NO_CONTENT => return Ok(None),
        status if status.is_success() && status != StatusCode::OK => {
            return Err(GarminError::Protocol)
        }
        _ => {}
    }
    let bytes = bounded_response(response, MAX_JSON_BYTES).await?;
    let body: Value = serde_json::from_slice(&bytes).map_err(|_| GarminError::Protocol)?;
    if !body.is_null() && !valid(&body) {
        return Err(GarminError::Protocol);
    }
    Ok(Some(bytes))
}
