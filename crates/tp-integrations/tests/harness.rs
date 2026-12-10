//! Harness OAuth and schedule reads against an in-process stub server that
//! serves the contract fixtures. No external process or network is used.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use reqwest::Url;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tp_integrations::harness::{
    HarnessClient, HarnessError, ScheduledWorkoutState, Tokens, CLIENT_ID,
};

const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../testdata/providers/harness"
);
const ACCESS_TOKEN_LIFETIME_S: u64 = 600;
const REDIRECT_STATUS: u16 = 302;
const OVERSIZED_BODY_BYTES: usize = 5 * 1024 * 1024;

#[derive(Clone, Debug)]
struct Request {
    method: String,
    path: String,
    query: HashMap<String, String>,
    headers: HashMap<String, String>,
    form: HashMap<String, String>,
}

type Handler = Arc<dyn Fn(&Request) -> (u16, String) + Send + Sync>;

struct Stub {
    origin: String,
    requests: Arc<Mutex<Vec<Request>>>,
}

impl Stub {
    async fn start(
        handler: impl Fn(&Request, &str) -> (u16, String) + Send + Sync + 'static,
    ) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let recorded = requests.clone();
        let handler_origin = origin.clone();
        let handler: Handler = Arc::new(move |request| handler(request, &handler_origin));
        tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    return;
                };
                let recorded = recorded.clone();
                let handler = handler.clone();
                tokio::spawn(async move {
                    let Some(request) = read_request(&mut stream).await else {
                        return;
                    };
                    recorded.lock().unwrap().push(request.clone());
                    let (status, body) = handler(&request);
                    // A redirect handler returns the Location target as its body.
                    let (location, body) = if status == REDIRECT_STATUS {
                        (format!("Location: {body}\r\n"), String::new())
                    } else {
                        (String::new(), body)
                    };
                    let response = format!(
                        "HTTP/1.1 {status} X\r\n{location}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(response.as_bytes()).await;
                });
            }
        });
        Self { origin, requests }
    }

    fn requests(&self, path: &str) -> Vec<Request> {
        self.requests
            .lock()
            .unwrap()
            .iter()
            .filter(|request| request.path == path)
            .cloned()
            .collect()
    }
}

async fn read_request(stream: &mut tokio::net::TcpStream) -> Option<Request> {
    let mut bytes = Vec::new();
    let mut buffer = [0; 4096];
    loop {
        let read = stream.read(&mut buffer).await.ok()?;
        if read == 0 {
            return None;
        }
        bytes.extend_from_slice(&buffer[..read]);
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let Some(end) = text.find("\r\n\r\n") else {
            continue;
        };
        let mut lines = text[..end].lines();
        let mut first = lines.next()?.split(' ');
        let method = first.next()?.to_owned();
        let target = first.next()?.to_owned();
        let headers: HashMap<String, String> = lines
            .filter_map(|line| line.split_once(':'))
            .map(|(key, value)| (key.trim().to_ascii_lowercase(), value.trim().to_owned()))
            .collect();
        let length: usize = headers
            .get("content-length")
            .and_then(|value| value.parse().ok())
            .unwrap_or(0);
        if bytes.len() < end + 4 + length {
            continue;
        }
        let url = Url::parse(&format!("http://stub{target}")).ok()?;
        let body = &bytes[end + 4..end + 4 + length];
        return Some(Request {
            method,
            path: url.path().to_owned(),
            query: url.query_pairs().into_owned().collect(),
            headers,
            form: url::form_urlencoded::parse(body).into_owned().collect(),
        });
    }
}

fn fixture(name: &str, origin: &str) -> String {
    std::fs::read_to_string(format!("{FIXTURES}/{name}"))
        .unwrap()
        .replace("{{origin}}", origin)
}

fn id_token(subject: &str) -> String {
    let encode = |value: Value| URL_SAFE_NO_PAD.encode(value.to_string());
    format!(
        "{}.{}.signature",
        encode(json!({"alg": "RS256"})),
        encode(json!({"sub": subject, "aud": CLIENT_ID}))
    )
}

/// Discovery, a PKCE-verifying token endpoint with rotating refresh tokens,
/// and the two-page schedule fixture.
fn harness(request: &Request, origin: &str) -> (u16, String) {
    match (request.method.as_str(), request.path.as_str()) {
        ("GET", "/.well-known/oauth-protected-resource/mcp") => {
            (200, fixture("resource-metadata.json", origin))
        }
        ("GET", "/oidc/.well-known/openid-configuration") => {
            (200, fixture("openid-configuration.json", origin))
        }
        ("POST", "/oidc/token") => token(request, origin),
        ("GET", "/api/v1/scheduled-workouts") => {
            if request.headers.get("authorization").map(String::as_str) != Some("Bearer access-1")
                && request.headers.get("authorization").map(String::as_str)
                    != Some("Bearer access-2")
            {
                return (401, fixture("error-unauthorized.json", origin));
            }
            match request.query.get("after").map(String::as_str) {
                None => (200, fixture("scheduled-workouts-page-1.json", origin)),
                Some("2030-01-01T08:00:00Z~6f1c1f43-6c55-4f0e-9a43-1c7a2a4c1a02") => {
                    (200, fixture("scheduled-workouts-page-2.json", origin))
                }
                Some(_) => (
                    400,
                    json!({"code": "invalid_cursor", "message": "x"}).to_string(),
                ),
            }
        }
        _ => (404, "{}".into()),
    }
}

fn token(request: &Request, origin: &str) -> (u16, String) {
    let form = &request.form;
    if form.get("client_id").map(String::as_str) != Some(CLIENT_ID)
        || form.get("resource") != Some(&format!("{origin}/mcp"))
    {
        return (400, json!({"error": "invalid_client"}).to_string());
    }
    match form.get("grant_type").map(String::as_str) {
        Some("authorization_code") => {
            let verifier = form.get("code_verifier").cloned().unwrap_or_default();
            let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
            if form.get("code").map(String::as_str) != Some(&format!("code-for-{challenge}")) {
                return (400, json!({"error": "invalid_grant"}).to_string());
            }
            (
                200,
                json!({
                    "access_token": "access-1",
                    "refresh_token": "refresh-1",
                    "expires_in": ACCESS_TOKEN_LIFETIME_S,
                    "id_token": id_token("athlete-subject"),
                    "token_type": "Bearer"
                })
                .to_string(),
            )
        }
        Some("refresh_token") if form.get("refresh_token").map(String::as_str) == Some("refresh-1") => (
            200,
            json!({"access_token": "access-2", "refresh_token": "refresh-2", "expires_in": ACCESS_TOKEN_LIFETIME_S}).to_string(),
        ),
        _ => (400, json!({"error": "invalid_grant"}).to_string()),
    }
}

/// Plays the browser: follows the authorization URL to the loopback redirect.
async fn approve_in_browser(
    authorization_url: &str,
    code_override: Option<&str>,
    state_override: Option<&str>,
) -> reqwest::Response {
    let url = Url::parse(authorization_url).unwrap();
    let query: HashMap<String, String> = url.query_pairs().into_owned().collect();
    let code = code_override
        .map(str::to_owned)
        .unwrap_or_else(|| format!("code-for-{}", query["code_challenge"]));
    let state = state_override.unwrap_or(&query["state"]);
    let mut callback = Url::parse(&query["redirect_uri"]).unwrap();
    callback
        .query_pairs_mut()
        .append_pair("code", &code)
        .append_pair("state", state);
    reqwest::get(callback).await.unwrap()
}

async fn sign_in(stub: &Stub) -> tp_integrations::harness::SignedIn {
    let client = HarnessClient::new(&stub.origin).unwrap();
    let attempt = client.begin_sign_in().await.unwrap();
    let url = attempt.authorization_url().to_owned();
    let browser = tokio::spawn(async move { approve_in_browser(&url, None, None).await });
    let signed_in = attempt.complete().await.unwrap();
    assert!(browser.await.unwrap().status().is_success());
    signed_in
}

fn stored(tokens: &Tokens) -> Value {
    serde_json::to_value(tokens).unwrap()
}

#[tokio::test]
async fn sign_in_discovers_the_server_and_exchanges_a_pkce_code_from_the_loopback() {
    let stub = Stub::start(harness).await;
    let client = HarnessClient::new(&stub.origin).unwrap();
    let attempt = client.begin_sign_in().await.unwrap();

    let url = Url::parse(attempt.authorization_url()).unwrap();
    assert_eq!(
        url.as_str().split('?').next().unwrap(),
        format!("{}/oidc/auth", stub.origin)
    );
    let query: HashMap<String, String> = url.query_pairs().into_owned().collect();
    assert_eq!(query["client_id"], CLIENT_ID);
    assert_eq!(query["response_type"], "code");
    assert_eq!(query["scope"], "openid offline_access coach");
    assert_eq!(query["resource"], format!("{}/mcp", stub.origin));
    assert_eq!(query["code_challenge_method"], "S256");
    let redirect = Url::parse(&query["redirect_uri"]).unwrap();
    assert_eq!(redirect.scheme(), "http");
    assert_eq!(redirect.host_str(), Some("127.0.0.1"));
    assert_eq!(redirect.path(), "/callback");
    assert_eq!(redirect.as_str(), attempt.redirect_uri());

    // Unrelated requests (favicon, probes) do not end the attempt.
    let mut favicon = redirect.clone();
    favicon.set_path("/favicon.ico");
    let auth = url.to_string();
    let browser = tokio::spawn(async move {
        assert_eq!(reqwest::get(favicon).await.unwrap().status(), 404);
        approve_in_browser(&auth, None, None).await
    });
    let signed_in = attempt.complete().await.unwrap();
    let page = browser.await.unwrap();
    assert!(page.text().await.unwrap().contains("return to TrainerPro"));
    assert_eq!(signed_in.account_id, "athlete-subject");
    let tokens = stored(&signed_in.tokens);
    assert_eq!(tokens["access_token"], "access-1");
    assert_eq!(tokens["refresh_token"], "refresh-1");
    assert_eq!(
        tokens["token_endpoint"],
        format!("{}/oidc/token", stub.origin)
    );
    assert!(!signed_in.tokens.needs_refresh());

    let exchange = &stub.requests("/oidc/token")[0];
    assert_eq!(exchange.form["redirect_uri"], query["redirect_uri"]);
}

#[tokio::test]
async fn mismatched_state_or_declined_consent_fails_without_a_token_request() {
    let stub = Stub::start(harness).await;
    let client = HarnessClient::new(&stub.origin).unwrap();

    let attempt = client.begin_sign_in().await.unwrap();
    let url = attempt.authorization_url().to_owned();
    let browser = tokio::spawn(async move { approve_in_browser(&url, None, Some("forged")).await });
    assert_eq!(
        attempt.complete().await.err(),
        Some(HarnessError::SignInMismatch)
    );
    browser.await.unwrap();

    let attempt = client.begin_sign_in().await.unwrap();
    let url = Url::parse(attempt.authorization_url()).unwrap();
    let query: HashMap<String, String> = url.query_pairs().into_owned().collect();
    let mut denied = Url::parse(&query["redirect_uri"]).unwrap();
    denied
        .query_pairs_mut()
        .append_pair("error", "access_denied")
        .append_pair("state", &query["state"]);
    let browser = tokio::spawn(async move { reqwest::get(denied).await.unwrap() });
    assert_eq!(
        attempt.complete().await.err(),
        Some(HarnessError::SignInDenied)
    );
    browser.await.unwrap();

    // A code minted for another verifier is rejected by the server.
    let attempt = client.begin_sign_in().await.unwrap();
    let url = attempt.authorization_url().to_owned();
    let browser = tokio::spawn(async move { approve_in_browser(&url, Some("stolen"), None).await });
    assert_eq!(
        attempt.complete().await.err(),
        Some(HarnessError::Authentication)
    );
    browser.await.unwrap();

    assert_eq!(stub.requests("/oidc/token").len(), 1);
}

#[tokio::test]
async fn refresh_rotates_tokens_and_a_rejected_refresh_requires_sign_in() {
    let stub = Stub::start(harness).await;
    let signed_in = sign_in(&stub).await;
    let client = HarnessClient::new(&stub.origin).unwrap();
    let refreshed = client.refresh(&signed_in.tokens).await.unwrap();
    let saved = stored(&refreshed);
    assert_eq!(saved["access_token"], "access-2");
    assert_eq!(saved["refresh_token"], "refresh-2");
    // The rotated token is now the only valid one.
    assert_eq!(
        client.refresh(&refreshed).await.err(),
        Some(HarnessError::Authentication)
    );
}

#[tokio::test]
async fn schedule_reads_follow_every_page_with_the_window_query() {
    let stub = Stub::start(harness).await;
    let signed_in = sign_in(&stub).await;
    let client = HarnessClient::new(&stub.origin).unwrap();
    let workouts = client
        .list_scheduled_workouts(
            &signed_in.tokens,
            "2030-01-01",
            "2030-01-04",
            "Europe/Zurich",
        )
        .await
        .unwrap();
    assert_eq!(
        workouts
            .iter()
            .map(|workout| (workout.data.sport.as_str(), workout.revision))
            .collect::<Vec<_>>(),
        vec![
            ("cycling", 1),
            ("running", 1),
            ("strength", 1),
            ("cycling", 2)
        ]
    );
    assert!(workouts
        .iter()
        .all(|w| w.state == ScheduledWorkoutState::Scheduled));
    assert_eq!(workouts[0].data.local_time.as_deref(), Some("07:30:00"));
    assert!(workouts[2].data.workout_definition.is_none());

    let pages = stub.requests("/api/v1/scheduled-workouts");
    assert_eq!(pages.len(), 2);
    for page in &pages {
        assert_eq!(page.headers["authorization"], "Bearer access-1");
        assert_eq!(page.query["view"], "current");
        assert_eq!(page.query["start_date"], "2030-01-01");
        assert_eq!(page.query["end_date"], "2030-01-04");
        assert_eq!(page.query["timezone"], "Europe/Zurich");
        assert_eq!(page.query["limit"], "100");
    }
    assert!(!pages[0].query.contains_key("after"));
}

#[tokio::test]
async fn status_codes_map_to_distinct_errors_and_partial_walks_fail() {
    for (status, expected) in [
        (401, HarnessError::Authentication),
        (403, HarnessError::Forbidden),
        (429, HarnessError::RateLimited),
        (503, HarnessError::Unavailable),
        (400, HarnessError::Protocol),
    ] {
        let stub = Stub::start(move |request, origin| match request.path.as_str() {
            "/api/v1/scheduled-workouts" => (status, fixture("error-unavailable.json", origin)),
            _ => harness(request, origin),
        })
        .await;
        let signed_in = sign_in(&stub).await;
        let client = HarnessClient::new(&stub.origin).unwrap();
        assert_eq!(
            client
                .list_scheduled_workouts(&signed_in.tokens, "2030-01-01", "2030-01-04", "UTC")
                .await
                .err(),
            Some(expected),
            "status {status}"
        );
    }

    // The second page failing must not yield the first page alone.
    let stub = Stub::start(|request, origin| match request.query.get("after") {
        Some(_) => (503, fixture("error-unavailable.json", origin)),
        None => harness(request, origin),
    })
    .await;
    let signed_in = sign_in(&stub).await;
    let client = HarnessClient::new(&stub.origin).unwrap();
    assert_eq!(
        client
            .list_scheduled_workouts(&signed_in.tokens, "2030-01-01", "2030-01-04", "UTC")
            .await
            .err(),
        Some(HarnessError::Unavailable)
    );

    // Malformed bodies and a cursor that never advances are protocol errors.
    for body in [
        "not json".to_owned(),
        json!({"items": [], "next_cursor": "same"}).to_string(),
    ] {
        let stub = Stub::start(move |request, origin| match request.path.as_str() {
            "/api/v1/scheduled-workouts" => (200, body.clone()),
            _ => harness(request, origin),
        })
        .await;
        let signed_in = sign_in(&stub).await;
        let client = HarnessClient::new(&stub.origin).unwrap();
        assert_eq!(
            client
                .list_scheduled_workouts(&signed_in.tokens, "2030-01-01", "2030-01-04", "UTC")
                .await
                .err(),
            Some(HarnessError::Protocol)
        );
    }
}

#[tokio::test]
async fn empty_windows_and_unreachable_servers_are_distinct() {
    let stub = Stub::start(|request, origin| match request.path.as_str() {
        "/api/v1/scheduled-workouts" => (200, fixture("scheduled-workouts-empty.json", origin)),
        _ => harness(request, origin),
    })
    .await;
    let signed_in = sign_in(&stub).await;
    let client = HarnessClient::new(&stub.origin).unwrap();
    assert!(client
        .list_scheduled_workouts(&signed_in.tokens, "2030-01-01", "2030-01-04", "UTC")
        .await
        .unwrap()
        .is_empty());

    let closed = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", closed.local_addr().unwrap());
    drop(closed);
    let client = HarnessClient::new(&origin).unwrap();
    assert_eq!(
        client.begin_sign_in().await.err(),
        Some(HarnessError::Network)
    );
    assert_eq!(
        client
            .list_scheduled_workouts(&signed_in.tokens, "2030-01-01", "2030-01-04", "UTC")
            .await
            .err(),
        Some(HarnessError::Network)
    );
}

#[tokio::test]
async fn discovery_rejects_foreign_resources_and_insecure_endpoints() {
    for (resource, endpoint) in [
        ("https://elsewhere.test/mcp", None),
        ("{{origin}}/mcp", Some("http://insecure.test/token")),
    ] {
        let stub = Stub::start(move |request, origin| match request.path.as_str() {
            "/.well-known/oauth-protected-resource/mcp" => (
                200,
                json!({"resource": resource.replace("{{origin}}", origin), "authorization_servers": [format!("{origin}/oidc")]}).to_string(),
            ),
            "/oidc/.well-known/openid-configuration" => {
                let mut metadata: Value =
                    serde_json::from_str(&fixture("openid-configuration.json", origin)).unwrap();
                if let Some(endpoint) = endpoint {
                    metadata["token_endpoint"] = json!(endpoint);
                }
                (200, metadata.to_string())
            }
            _ => harness(request, origin),
        })
        .await;
        let client = HarnessClient::new(&stub.origin).unwrap();
        assert_eq!(
            client.begin_sign_in().await.err(),
            Some(HarnessError::Protocol)
        );
    }
    for origin in [
        "http://harness.test",
        "https://user:pass@harness.test",
        "https://harness.test/path",
        "not a url",
    ] {
        assert_eq!(
            HarnessClient::new(origin).err(),
            Some(HarnessError::InvalidRequest)
        );
    }
    assert!(HarnessClient::new("https://harness-cloud.prolabs.space").is_ok());
}

#[test]
fn persisted_tokens_keep_their_json_contract() {
    let saved = json!({
        "access_token": "synthetic-access",
        "refresh_token": "synthetic-refresh",
        "token_endpoint": "https://auth.test/oidc/token",
        "expires_at_unix_s": 0
    });
    let tokens: Tokens = serde_json::from_value(saved.clone()).unwrap();
    assert_eq!(stored(&tokens), saved);
    assert!(tokens.needs_refresh());
}

#[tokio::test]
async fn redirects_are_not_followed_and_oversized_bodies_are_refused() {
    let elsewhere = Stub::start(|_, _| (200, fixture("scheduled-workouts-empty.json", ""))).await;
    let target = format!("{}/api/v1/scheduled-workouts", elsewhere.origin);
    let oversized = format!(
        "{{\"items\": [], \"next_cursor\": null, \"padding\": \"{}\"}}",
        "x".repeat(OVERSIZED_BODY_BYTES)
    );
    for (status, body) in [(REDIRECT_STATUS, String::new()), (200, oversized)] {
        let target = target.clone();
        let stub = Stub::start(move |request, origin| match request.path.as_str() {
            "/api/v1/scheduled-workouts" if status == REDIRECT_STATUS => {
                (REDIRECT_STATUS, target.clone())
            }
            "/api/v1/scheduled-workouts" => (200, body.clone()),
            _ => harness(request, origin),
        })
        .await;
        let signed_in = sign_in(&stub).await;
        let client = HarnessClient::new(&stub.origin).unwrap();
        let expected = if status == REDIRECT_STATUS {
            HarnessError::Protocol
        } else {
            HarnessError::ResponseTooLarge
        };
        assert_eq!(
            client
                .list_scheduled_workouts(&signed_in.tokens, "2030-01-01", "2030-01-04", "UTC")
                .await
                .err(),
            Some(expected)
        );
    }
    assert!(elsewhere.requests("/api/v1/scheduled-workouts").is_empty());
}
