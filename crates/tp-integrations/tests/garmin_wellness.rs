//! Synthetic Garmin Connect wellness reads through the public client.
use serde_json::json;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tp_integrations::garmin::{
    GarminClient, GarminEndpoints, GarminError, Tokens, WellnessResource::*,
};

const DATE: &str = "2024-02-29";
const START: &str = "2024-02-02";
const OK: &str = "200 OK";

fn tokens() -> Tokens {
    serde_json::from_value(json!({
        "access_token":"synthetic-access", "refresh_token":"synthetic-refresh", "client_id":"test"
    }))
    .unwrap()
}

struct Stub {
    client: GarminClient,
    requests: Arc<Mutex<Vec<String>>>,
}

impl Stub {
    async fn new(status: &str, body: &str) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let client = GarminClient::with_endpoints(&GarminEndpoints {
            api_base: base.clone(),
            sso_base: base.clone(),
            token_url: format!("{base}/token"),
        })
        .unwrap();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&requests);
        let response = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let mut stream = BufReader::new(stream);
                let mut request = String::new();
                while !request.ends_with("\r\n\r\n") {
                    if stream.read_line(&mut request).await.unwrap_or(0) == 0 {
                        return;
                    }
                }
                recorded.lock().unwrap().push(request);
                let _ = stream.write_all(response.as_bytes()).await;
            }
        });
        Self { client, requests }
    }

    fn assert_one_get(&self, path: &str) {
        let requests = self.requests.lock().unwrap();
        assert_eq!(requests.len(), 1);
        let request = &requests[0];
        assert_eq!(
            request.lines().next().unwrap(),
            format!("GET {path} HTTP/1.1")
        );
        assert!(request
            .to_ascii_lowercase()
            .contains("authorization: bearer synthetic-access\r\n"));
        assert!(!request.contains("synthetic-refresh"));
    }
}

#[tokio::test]
async fn detail_reads_preserve_bytes_and_all_readiness_snapshots() {
    for (resource, path, body) in [
        (
            DailySummary,
            "/usersummary-service/v2/dailysummaries?startDate=2024-02-29&endDate=2024-02-29",
            r#"{"data":[{"calendarDate":"2024-02-29", "restingHeartRate":55,"averageStressLevel":0,"bodyBatteryHighestValue":88}]}"#,
        ),
        (
            Sleep,
            "/sleep-service/sleep/dailySleepData?date=2024-02-29",
            r#"{ "dailySleepDTO":{"calendarDate":"2024-02-29","sleepTimeSeconds":25000,"averageRespirationValue":12.5}, "avgOvernightHrv":null, "sleepLevels":[] }"#,
        ),
        (
            Hrv,
            "/hrv-service/hrv/2024-02-29",
            r#"{"hrvSummary":{"calendarDate":"2024-02-29","lastNightAvg":45,"weeklyAvg":47},"hrvReadings":[{"hrvValue":41}]}"#,
        ),
        (
            Respiration,
            "/wellness-service/wellness/daily/respiration/2024-02-29",
            r#"{"calendarDate":"2024-02-29","avgWakingRespirationValue":15,"avgSleepRespirationValue":12,"respirationValuesArray":[]}"#,
        ),
        (
            TrainingReadiness,
            "/metrics-service/metrics/trainingreadiness/2024-02-29",
            r#"[{"calendarDate":"2024-02-29","inputContext":"AFTER_WAKEUP_RESET","score":78},
             {"calendarDate":"2024-02-29","score":52,"recoveryTime":90}]"#,
        ),
    ] {
        let stub = Stub::new(OK, body).await;
        let bytes = stub
            .client
            .read_wellness_day(&tokens(), resource, DATE)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(bytes, body.as_bytes());
        stub.assert_one_get(path);
    }
}

#[tokio::test]
async fn ranges_preserve_gaps_and_provider_order_across_the_inclusive_bounds() {
    for (resource, path, body) in [
        (
            DailySummary,
            "/usersummary-service/v2/dailysummaries?startDate=2024-02-02&endDate=2024-02-29",
            r#"{"data":[{"calendarDate":"2024-02-29"},{"calendarDate":"2024-02-02"}]}"#,
        ),
        (
            Sleep,
            "/sleep-service/stats/sleep/daily/2024-02-02/2024-02-29",
            r#"{"individualStats":[{"calendarDate":"2024-02-02","totalSleepSeconds":null}]}"#,
        ),
        (
            Hrv,
            "/hrv-service/hrv/daily/2024-02-02/2024-02-29",
            r#"{"hrvSummaries":[{"calendarDate":"2024-02-29","status":"BALANCED"}]}"#,
        ),
        (
            Respiration,
            "/usersummary-service/stats/respiration/daily/2024-02-02/2024-02-29",
            r#"[{"calendarDate":"2024-02-02","avgSleepRespirationValue":null}]"#,
        ),
        (
            TrainingReadiness,
            "/metrics-service/metrics/trainingreadiness/2024-02-02/2024-02-29",
            r#"[{"calendarDate":"2024-02-02","score":64},{"calendarDate":"2024-02-02","score":20}]"#,
        ),
    ] {
        let stub = Stub::new(OK, body).await;
        let bytes = stub
            .client
            .read_wellness_range(&tokens(), resource, START, DATE)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(bytes, body.as_bytes());
        stub.assert_one_get(path);
    }
}

#[tokio::test]
async fn invalid_calendar_requests_do_not_reach_the_provider() {
    let stub = Stub::new(OK, "null").await;
    for invalid in [
        "2023-02-29",
        "2024-2-29",
        "2024-02-29/extra",
        "2024-02-29?date=x",
    ] {
        assert_eq!(
            stub.client.read_wellness_day(&tokens(), Hrv, invalid).await,
            Err(GarminError::InvalidRequest)
        );
        assert_eq!(
            stub.client
                .read_wellness_range(&tokens(), DailySummary, START, invalid)
                .await,
            Err(GarminError::InvalidRequest)
        );
    }
    for (resource, start, end) in [
        (Hrv, DATE, START),
        (Sleep, "2024-02-01", DATE),
        (TrainingReadiness, "today", DATE),
    ] {
        assert_eq!(
            stub.client
                .read_wellness_range(&tokens(), resource, start, end)
                .await,
            Err(GarminError::InvalidRequest)
        );
    }
    assert!(stub.requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn preserves_sparse_days_and_distinguishes_no_content_from_errors() {
    for (resource, body) in [
        (Hrv, "null"),
        (Hrv, r#"{"hrvSummary":null}"#),
        (
            Respiration,
            r#"{"calendarDate":"2024-02-29","avgSleepRespirationValue":null}"#,
        ),
        (Sleep, r#"{"dailySleepDTO":null}"#),
        (TrainingReadiness, "[]"),
        (TrainingReadiness, "{}"),
        (
            TrainingReadiness,
            r#"{"calendarDate":"2024-02-29","score":0}"#,
        ),
        (DailySummary, r#"{"data":[]}"#),
    ] {
        let stub = Stub::new(OK, body).await;
        assert_eq!(
            stub.client
                .read_wellness_day(&tokens(), resource, DATE)
                .await
                .unwrap()
                .unwrap(),
            body.as_bytes()
        );
    }
    let no_content = Stub::new("204 No Content", "").await;
    assert_eq!(
        no_content
            .client
            .read_wellness_day(&tokens(), Hrv, DATE)
            .await,
        Ok(None)
    );
    for (status, error) in [
        ("401 Unauthorized", GarminError::Authentication),
        ("403 Forbidden", GarminError::Challenge),
        ("429 Too Many Requests", GarminError::RateLimited),
        ("500 Internal Server Error", GarminError::Protocol),
    ] {
        let stub = Stub::new(status, "sensitive upstream error").await;
        assert_eq!(
            stub.client.read_wellness_day(&tokens(), Hrv, DATE).await,
            Err(error)
        );
        stub.assert_one_get("/hrv-service/hrv/2024-02-29");
    }
}

#[tokio::test]
async fn rejects_partial_and_oversized_success_responses() {
    const OVERSIZED_JSON_BYTES: usize = 8 * 1024 * 1024 + 1;
    for (status, body, error) in [
        (
            "206 Partial Content",
            "null".to_owned(),
            GarminError::Protocol,
        ),
        (
            OK,
            " ".repeat(OVERSIZED_JSON_BYTES),
            GarminError::ResponseTooLarge,
        ),
    ] {
        let stub = Stub::new(status, &body).await;
        assert_eq!(
            stub.client.read_wellness_day(&tokens(), Hrv, DATE).await,
            Err(error)
        );
    }
}

#[tokio::test]
async fn rejects_unexpected_responses_and_misdated_records() {
    for (resource, body) in [
        (Hrv, "truncated"),
        (Hrv, r#"{"error":"unexpected"}"#),
        (Hrv, r#"{"hrvSummary":{"calendarDate":"2024-02-28"}}"#),
        (Sleep, r#"{"dailySleepDTO":"missing"}"#),
        (Respiration, r#"{"calendarDate":"2024-02-28"}"#),
        (
            TrainingReadiness,
            r#"[{"calendarDate":"2024-02-29"},{"calendarDate":"2024-03-01"}]"#,
        ),
    ] {
        let stub = Stub::new(OK, body).await;
        assert_eq!(
            stub.client
                .read_wellness_day(&tokens(), resource, DATE)
                .await,
            Err(GarminError::Protocol)
        );
    }
    for (resource, body) in [
        (Hrv, r#"{"hrvSummaries":"unexpected"}"#),
        (Respiration, r#"[{"calendarDate":"2024-03-01"}]"#),
        (TrainingReadiness, "{}"),
        (
            Sleep,
            r#"{"individualStats":[{"calendarDate":"2024-02-01"}]}"#,
        ),
        (
            DailySummary,
            r#"{"data":[{"calendarDate":"2024-02-29"},{"calendarDate":"2024-02-16x"}]}"#,
        ),
        (TrainingReadiness, r#"[{"score":99}]"#),
    ] {
        let stub = Stub::new(OK, body).await;
        assert_eq!(
            stub.client
                .read_wellness_range(&tokens(), resource, START, DATE)
                .await,
            Err(GarminError::Protocol)
        );
    }
}
