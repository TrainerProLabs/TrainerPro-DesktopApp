//! Harness delegated OAuth (PKCE, loopback redirect) and scheduled-workout reads.
//!
//! The client discovers the authorization server from the Harness origin, runs
//! one browser sign-in through a loopback listener, refreshes rotated tokens and
//! pages the current schedule. Callers own credential storage, account
//! coordination, persistence and WorkoutSpec validation.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use reqwest::{Client, RequestBuilder, Response, StatusCode, Url};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

pub const PROVIDER_ID: &str = "harness";
pub const PRODUCTION_ORIGIN: &str = "https://harness-cloud.prolabs.space";
/// Exact CIMD client identity listed in Harness's `HARNESS_OAUTH_CLIENTS`. It is
/// the same for every Harness installation, whatever origin the client calls.
pub const CLIENT_ID: &str = "https://harness-cloud.prolabs.space/oauth/trainerpro-desktop.json";

/// Harness ends the description of every workout it delivers to Garmin with a line
/// starting with this marker, followed by its delivery ID. It identifies a Garmin
/// calendar copy of a Harness workout by provenance rather than by equal content.
pub const GARMIN_DELIVERY_MARKER: &str = "Harness delivery ";

const SCOPES: &str = "openid offline_access coach";
const RESOURCE_METADATA_PATH: &str = "/.well-known/oauth-protected-resource/mcp";
const RESOURCE_PATH: &str = "/mcp";
const OIDC_METADATA_PATH: &str = "/.well-known/openid-configuration";
const SCHEDULED_WORKOUTS_PATH: &str = "/api/v1/scheduled-workouts";
const LOOPBACK_HOST: &str = "127.0.0.1";
const LOOPBACK_CALLBACK_PATH: &str = "/callback";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const SCHEDULE_PAGE_LIMIT: &str = "100";
const MAX_SCHEDULE_PAGES: usize = 50;
const MAX_JSON_BYTES: usize = 4 * 1024 * 1024;
const MAX_CALLBACK_REQUEST_BYTES: usize = 8 * 1024;
const CALLBACK_READ_TIMEOUT: Duration = Duration::from_secs(10);
const TOKEN_REFRESH_MARGIN_S: u64 = 60;
const PKCE_VERIFIER_BYTES: usize = 32;
const STATE_BYTES: usize = 32;
const MAX_ACCOUNT_ID_CHARS: usize = 256;
const SIGNED_IN_PAGE: &str = "<!doctype html><title>TrainerPro</title><p>Signed in to Harness. You can close this tab and return to TrainerPro.</p>";
const SIGN_IN_FAILED_PAGE: &str = "<!doctype html><title>TrainerPro</title><p>Harness sign-in did not complete. Return to TrainerPro and try again.</p>";

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum HarnessError {
    #[error("Invalid Harness request.")]
    InvalidRequest,
    #[error("Could not reach Harness.")]
    Network,
    #[error("Harness sign-in expired or was rejected.")]
    Authentication,
    #[error("Harness denied access to this account.")]
    Forbidden,
    #[error("Harness rate limit exceeded.")]
    RateLimited,
    #[error("Harness is temporarily unavailable.")]
    Unavailable,
    #[error("Harness returned an unexpected response.")]
    Protocol,
    #[error("Harness response exceeds the supported size limit.")]
    ResponseTooLarge,
    #[error("Harness sign-in was declined.")]
    SignInDenied,
    #[error("The Harness sign-in response did not match this attempt.")]
    SignInMismatch,
}

type R<T> = Result<T, HarnessError>;

// Deliberately no Debug implementation: tokens do not belong in logs.
#[derive(Serialize, Deserialize)]
pub struct Tokens {
    access_token: String,
    refresh_token: String,
    token_endpoint: String,
    expires_at_unix_s: Option<u64>,
}

impl Tokens {
    /// Whether the caller should refresh and durably store the returned tokens
    /// before starting an authenticated operation.
    pub fn needs_refresh(&self) -> bool {
        self.expires_at_unix_s
            .is_none_or(|expires| now_unix_s().saturating_add(TOKEN_REFRESH_MARGIN_S) >= expires)
    }
}

pub struct SignedIn {
    pub tokens: Tokens,
    /// The OIDC subject of the signed-in Harness athlete.
    pub account_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScheduledWorkoutState {
    Scheduled,
    Cancelled,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ScheduledWorkout {
    pub id: String,
    pub revision: i64,
    pub state: ScheduledWorkoutState,
    pub data: ScheduledWorkoutData,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ScheduledWorkoutData {
    pub date: String,
    #[serde(default)]
    pub local_time: Option<String>,
    pub timezone: String,
    /// Kept as text so a sport added by Harness is skipped rather than fatal.
    pub sport: String,
    #[serde(default)]
    pub title: Option<String>,
    /// WorkoutSpec/1 JSON for cycling and running; absent for descriptive sessions.
    #[serde(default)]
    pub workout_definition: Option<Value>,
}

#[derive(Deserialize)]
struct SchedulePage {
    items: Vec<ScheduledWorkout>,
    next_cursor: Option<String>,
}

#[derive(Deserialize)]
struct ResourceMetadata {
    resource: String,
    authorization_servers: Vec<String>,
}

#[derive(Deserialize)]
struct AuthorizationMetadata {
    issuer: String,
    authorization_endpoint: String,
    token_endpoint: String,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: Option<u64>,
    id_token: Option<String>,
}

pub struct HarnessClient {
    http: Client,
    origin: Url,
}

impl HarnessClient {
    /// `origin` must be HTTPS, except plain HTTP on a loopback host for local tests.
    pub fn new(origin: &str) -> R<Self> {
        let origin = secure_url(origin)?;
        if origin.path() != "/" || origin.query().is_some() || origin.fragment().is_some() {
            return Err(HarnessError::InvalidRequest);
        }
        Ok(Self {
            http: Client::builder()
                .timeout(REQUEST_TIMEOUT)
                // Bearer tokens and codes are never replayed to a redirect target.
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .map_err(|_| HarnessError::Network)?,
            origin,
        })
    }

    fn origin_str(&self) -> &str {
        self.origin.as_str().trim_end_matches('/')
    }

    fn resource(&self) -> String {
        format!("{}{RESOURCE_PATH}", self.origin_str())
    }

    /// Discover the authorization server, bind the loopback listener and build
    /// the PKCE authorization URL for the browser.
    pub async fn begin_sign_in(&self) -> R<SignInAttempt> {
        let resource = self.resource();
        let metadata: ResourceMetadata = self
            .get_json(&format!("{}{RESOURCE_METADATA_PATH}", self.origin_str()))
            .await?;
        if metadata.resource != resource {
            return Err(HarnessError::Protocol);
        }
        let issuer = metadata
            .authorization_servers
            .first()
            .ok_or(HarnessError::Protocol)?;
        secure_url(issuer).map_err(|_| HarnessError::Protocol)?;
        let server: AuthorizationMetadata = self
            .get_json(&format!(
                "{}{OIDC_METADATA_PATH}",
                issuer.trim_end_matches('/')
            ))
            .await?;
        if server.issuer.trim_end_matches('/') != issuer.trim_end_matches('/') {
            return Err(HarnessError::Protocol);
        }
        let mut authorization_url =
            secure_url(&server.authorization_endpoint).map_err(|_| HarnessError::Protocol)?;
        secure_url(&server.token_endpoint).map_err(|_| HarnessError::Protocol)?;

        let listener = TcpListener::bind((LOOPBACK_HOST, 0))
            .await
            .map_err(|_| HarnessError::Network)?;
        let port = listener
            .local_addr()
            .map_err(|_| HarnessError::Network)?
            .port();
        let redirect_uri = format!("http://{LOOPBACK_HOST}:{port}{LOOPBACK_CALLBACK_PATH}");
        let verifier = random_token(PKCE_VERIFIER_BYTES)?;
        let state = random_token(STATE_BYTES)?;
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        authorization_url
            .query_pairs_mut()
            .append_pair("response_type", "code")
            .append_pair("client_id", CLIENT_ID)
            .append_pair("redirect_uri", &redirect_uri)
            .append_pair("scope", SCOPES)
            .append_pair("resource", &resource)
            .append_pair("state", &state)
            .append_pair("code_challenge", &challenge)
            .append_pair("code_challenge_method", "S256")
            .append_pair("prompt", "consent");
        Ok(SignInAttempt {
            http: self.http.clone(),
            listener,
            authorization_url: authorization_url.into(),
            redirect_uri,
            state,
            verifier,
            token_endpoint: server.token_endpoint,
            resource,
        })
    }

    pub async fn refresh(&self, tokens: &Tokens) -> R<Tokens> {
        let response = self
            .http
            .post(&tokens.token_endpoint)
            .form(&[
                ("grant_type", "refresh_token"),
                ("refresh_token", tokens.refresh_token.as_str()),
                ("client_id", CLIENT_ID),
                ("resource", &self.resource()),
            ])
            .send()
            .await
            .map_err(|_| HarnessError::Network)?;
        let body = token_response(response).await?;
        Ok(Tokens {
            access_token: body.access_token,
            // A server that does not rotate keeps the previous refresh token valid.
            refresh_token: body
                .refresh_token
                .unwrap_or_else(|| tokens.refresh_token.clone()),
            token_endpoint: tokens.token_endpoint.clone(),
            expires_at_unix_s: body.expires_in.map(|s| now_unix_s().saturating_add(s)),
        })
    }

    /// Read every current-view page for an inclusive local-date window. A
    /// partial walk is an error so callers never reconcile against it.
    pub async fn list_scheduled_workouts(
        &self,
        tokens: &Tokens,
        start_date: &str,
        end_date: &str,
        time_zone: &str,
    ) -> R<Vec<ScheduledWorkout>> {
        let mut workouts = Vec::new();
        let mut cursor: Option<String> = None;
        for _ in 0..MAX_SCHEDULE_PAGES {
            let mut query = vec![
                ("view", "current"),
                ("start_date", start_date),
                ("end_date", end_date),
                ("timezone", time_zone),
                ("limit", SCHEDULE_PAGE_LIMIT),
            ];
            if let Some(after) = &cursor {
                query.push(("after", after));
            }
            let page: SchedulePage = read_json(
                self.authorized(
                    self.http
                        .get(format!("{}{SCHEDULED_WORKOUTS_PATH}", self.origin_str()))
                        .query(&query),
                    tokens,
                )
                .send()
                .await
                .map_err(|_| HarnessError::Network)?,
            )
            .await?;
            workouts.extend(page.items);
            match page.next_cursor {
                Some(next) if cursor.as_ref() != Some(&next) => cursor = Some(next),
                Some(_) => return Err(HarnessError::Protocol),
                None => return Ok(workouts),
            }
        }
        Err(HarnessError::ResponseTooLarge)
    }

    fn authorized(&self, request: RequestBuilder, tokens: &Tokens) -> RequestBuilder {
        request.bearer_auth(&tokens.access_token)
    }

    async fn get_json<T: DeserializeOwned>(&self, url: &str) -> R<T> {
        read_json(
            self.http
                .get(url)
                .send()
                .await
                .map_err(|_| HarnessError::Network)?,
        )
        .await
    }
}

/// One browser sign-in. Dropping it closes the loopback listener.
pub struct SignInAttempt {
    http: Client,
    listener: TcpListener,
    authorization_url: String,
    redirect_uri: String,
    state: String,
    verifier: String,
    token_endpoint: String,
    resource: String,
}

impl SignInAttempt {
    pub fn authorization_url(&self) -> &str {
        &self.authorization_url
    }

    pub fn redirect_uri(&self) -> &str {
        &self.redirect_uri
    }

    /// Wait for the browser's callback, then exchange the code. Requests to
    /// other paths are answered with 404 and do not end the attempt.
    pub async fn complete(self) -> R<SignedIn> {
        let code = self.receive_code().await?;
        let response = self
            .http
            .post(&self.token_endpoint)
            .form(&[
                ("grant_type", "authorization_code"),
                ("code", code.as_str()),
                ("redirect_uri", self.redirect_uri.as_str()),
                ("client_id", CLIENT_ID),
                ("code_verifier", self.verifier.as_str()),
                ("resource", self.resource.as_str()),
            ])
            .send()
            .await
            .map_err(|_| HarnessError::Network)?;
        let body = token_response(response).await?;
        let account_id = body
            .id_token
            .as_deref()
            .and_then(id_token_subject)
            .ok_or(HarnessError::Protocol)?;
        Ok(SignedIn {
            tokens: Tokens {
                access_token: body.access_token,
                refresh_token: body.refresh_token.ok_or(HarnessError::Protocol)?,
                token_endpoint: self.token_endpoint,
                expires_at_unix_s: body.expires_in.map(|s| now_unix_s().saturating_add(s)),
            },
            account_id,
        })
    }

    async fn receive_code(&self) -> R<String> {
        let expected_state = Arc::new(self.state.clone());
        let (sender, mut receiver) = mpsc::channel(1);
        loop {
            tokio::select! {
                accepted = self.listener.accept() => {
                    let (stream, _) = accepted.map_err(|_| HarnessError::Network)?;
                    // Browsers may open idle speculative connections; each is
                    // read independently so one cannot stall the real callback.
                    let sender = sender.clone();
                    let expected_state = expected_state.clone();
                    tokio::spawn(async move {
                        if let Some(outcome) = answer_callback(stream, &expected_state).await {
                            let _ = sender.send(outcome).await;
                        }
                    });
                }
                Some(outcome) = receiver.recv() => return outcome,
            }
        }
    }
}

/// Returns `None` for requests that are not the callback.
async fn answer_callback(mut stream: TcpStream, expected_state: &str) -> Option<R<String>> {
    let target = tokio::time::timeout(CALLBACK_READ_TIMEOUT, read_request_target(&mut stream))
        .await
        .ok()
        .flatten()?;
    let url = Url::parse(&format!("http://{LOOPBACK_HOST}{target}")).ok()?;
    if url.path() != LOOPBACK_CALLBACK_PATH {
        let _ = stream
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await;
        return None;
    }
    let outcome = callback_code(&url, expected_state);
    let page = if outcome.is_ok() {
        SIGNED_IN_PAGE
    } else {
        SIGN_IN_FAILED_PAGE
    };
    let _ = stream
        .write_all(
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}",
                page.len()
            )
            .as_bytes(),
        )
        .await;
    Some(outcome)
}

fn callback_code(url: &Url, expected_state: &str) -> R<String> {
    let single = |name: &str| {
        let mut values = url.query_pairs().filter(|(key, _)| key == name);
        match (values.next(), values.next()) {
            (Some((_, value)), None) => Some(value.into_owned()),
            _ => None,
        }
    };
    if single("state").as_deref() != Some(expected_state) {
        return Err(HarnessError::SignInMismatch);
    }
    if let Some(error) = single("error") {
        return Err(if error == "access_denied" {
            HarnessError::SignInDenied
        } else {
            HarnessError::Protocol
        });
    }
    single("code")
        .filter(|code| !code.is_empty())
        .ok_or(HarnessError::Protocol)
}

async fn read_request_target(stream: &mut TcpStream) -> Option<String> {
    let mut bytes = Vec::new();
    let mut buffer = [0; 1024];
    while !bytes.windows(4).any(|window| window == b"\r\n\r\n") {
        let read = stream.read(&mut buffer).await.ok()?;
        if read == 0 || bytes.len() + read > MAX_CALLBACK_REQUEST_BYTES {
            return None;
        }
        bytes.extend_from_slice(&buffer[..read]);
    }
    let head = String::from_utf8(bytes).ok()?;
    let mut parts = head.lines().next()?.split(' ');
    match (parts.next(), parts.next()) {
        (Some("GET"), Some(target)) if target.starts_with('/') => Some(target.to_owned()),
        _ => None,
    }
}

fn id_token_subject(id_token: &str) -> Option<String> {
    // The ID token comes straight from the token endpoint over TLS, so its
    // claims identify the account without a second signature check (OIDC 3.1.3.7).
    let payload = URL_SAFE_NO_PAD.decode(id_token.split('.').nth(1)?).ok()?;
    let claims: Value = serde_json::from_slice(&payload).ok()?;
    let subject = claims.get("sub")?.as_str()?;
    (!subject.is_empty() && subject.chars().count() <= MAX_ACCOUNT_ID_CHARS)
        .then(|| subject.to_owned())
}

async fn token_response(response: Response) -> R<TokenResponse> {
    let status = response.status();
    if status == StatusCode::BAD_REQUEST || status == StatusCode::UNAUTHORIZED {
        // invalid_grant, a revoked refresh token, or a rejected client all
        // require a fresh sign-in.
        return Err(HarnessError::Authentication);
    }
    read_json(response).await
}

async fn read_json<T: DeserializeOwned>(response: Response) -> R<T> {
    let bytes = bounded_response(response).await?;
    serde_json::from_slice(&bytes).map_err(|_| HarnessError::Protocol)
}

async fn bounded_response(mut response: Response) -> R<Vec<u8>> {
    match response.status() {
        StatusCode::UNAUTHORIZED => return Err(HarnessError::Authentication),
        StatusCode::FORBIDDEN => return Err(HarnessError::Forbidden),
        StatusCode::TOO_MANY_REQUESTS => return Err(HarnessError::RateLimited),
        status if status.is_server_error() => return Err(HarnessError::Unavailable),
        status if !status.is_success() => return Err(HarnessError::Protocol),
        _ => {}
    }
    if response
        .content_length()
        .is_some_and(|size| size > MAX_JSON_BYTES as u64)
    {
        return Err(HarnessError::ResponseTooLarge);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| HarnessError::Network)? {
        if chunk.len() > MAX_JSON_BYTES.saturating_sub(bytes.len()) {
            return Err(HarnessError::ResponseTooLarge);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

fn secure_url(value: &str) -> R<Url> {
    let url = Url::parse(value).map_err(|_| HarnessError::InvalidRequest)?;
    let loopback = matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"));
    let secure = url.scheme() == "https" || (url.scheme() == "http" && loopback);
    if !secure || !url.username().is_empty() || url.password().is_some() {
        return Err(HarnessError::InvalidRequest);
    }
    Ok(url)
}

fn random_token(bytes: usize) -> R<String> {
    let mut buffer = vec![0; bytes];
    getrandom::fill(&mut buffer).map_err(|_| HarnessError::InvalidRequest)?;
    Ok(URL_SAFE_NO_PAD.encode(buffer))
}

fn now_unix_s() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}
