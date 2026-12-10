//! Harness authentication and plan-source adapters. The dispatcher owns capability
//! validation and the per-provider guard; `tp-integrations` owns the OAuth protocol.

use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;
use tokio::sync::{watch, Mutex};
use tp_integrations::harness::{
    HarnessClient, HarnessError, SignedIn, Tokens, PRODUCTION_ORIGIN, PROVIDER_ID,
};

use super::providers::{require_active, PlanSyncReport, ProviderOperations};
use crate::app_error::AppError;
use crate::app_state::{now_unix_ms, AppState};
use crate::database::provider_connections;

type R<T> = Result<T, AppError>;

/// Harness keeps a missed workout visible in Next Up for a week, so the read
/// looks back that far only to clear workouts cancelled after their date.
const SYNC_LOOKBACK_DAYS: i64 = 7;
const SYNC_LOOKAHEAD_DAYS: i64 = 3;
/// A browser sign-in the rider abandons without cancelling ends on its own.
const SIGN_IN_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10 * 60);
const FALLBACK_TIME_ZONE: &str = "UTC";
/// Debug and TrainerPro QA builds may point at a developer's Harness deployment.
const ORIGIN_OVERRIDE_ENV: &str = "TRAINERPRO_HARNESS_ORIGIN";
const QA_IDENTIFIER: &str = "com.trainerpro.desktop.qa";

pub fn origin_for(bundle_identifier: &str) -> String {
    let overridable = cfg!(debug_assertions) || bundle_identifier == QA_IDENTIFIER;
    overridable
        .then(|| std::env::var(ORIGIN_OVERRIDE_ENV).ok())
        .flatten()
        .filter(|origin| !origin.trim().is_empty())
        .unwrap_or_else(|| PRODUCTION_ORIGIN.into())
}

#[derive(Default)]
pub struct HarnessSignInState(Mutex<Option<SignInAttempt>>);

struct SignInAttempt {
    id: String,
    cancelled: watch::Sender<bool>,
    committing: bool,
}

impl HarnessSignInState {
    pub async fn cancel(&self) {
        if let Some(attempt) = self.0.lock().await.as_ref() {
            if !attempt.committing {
                attempt.cancelled.send_replace(true);
            }
        }
    }

    async fn cancel_attempt(&self, id: &str) {
        if let Some(attempt) = self.0.lock().await.as_ref() {
            if attempt.id == id && !attempt.committing {
                attempt.cancelled.send_replace(true);
            }
        }
    }

    // Cancellation wins until this boundary. Credential persistence then runs
    // to completion, so dropping an async keyring task cannot leave orphan tokens.
    async fn begin_commit(&self, id: &str) -> bool {
        let mut pending = self.0.lock().await;
        let Some(attempt) = pending.as_mut().filter(|attempt| attempt.id == id) else {
            return false;
        };
        if *attempt.cancelled.borrow() {
            return false;
        }
        attempt.committing = true;
        true
    }
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum HarnessSignInResult {
    Connected,
    Cancelled,
}

#[tauri::command]
pub async fn connect_harness(
    app: AppHandle,
    state: State<'_, AppState>,
    operations: State<'_, HarnessSignInState>,
    providers: State<'_, ProviderOperations>,
    attempt_id: String,
) -> R<HarnessSignInResult> {
    // Account changes and plan reads stay serialized. Cancellation only signals
    // this attempt and deliberately does not acquire this guard.
    let _operation = providers.acquire(PROVIDER_ID)?;
    let id = uuid::Uuid::parse_str(&attempt_id)
        .map_err(|_| AppError::new("harness_sign_in", "Invalid Harness sign-in attempt."))?
        .to_string();
    let (cancel_sender, mut cancelled) = watch::channel(false);
    *operations.0.lock().await = Some(SignInAttempt {
        id: id.clone(),
        cancelled: cancel_sender,
        committing: false,
    });
    let signed_in = tokio::select! {
        biased;
        _ = cancelled.changed() => Ok(None),
        result = tokio::time::timeout(SIGN_IN_TIMEOUT, async {
            let client = HarnessClient::new(&state.harness_origin).map_err(api_error)?;
            let attempt = client.begin_sign_in().await.map_err(api_error)?;
            app.opener()
                .open_url(attempt.authorization_url(), None::<String>)
                .map_err(|_| AppError::new("harness_sign_in", "Could not open the browser for Harness sign-in."))?;
            attempt.complete().await.map_err(api_error).map(Some)
        }) => result.unwrap_or(Ok(None)),
    };
    let result = match signed_in {
        Ok(Some(signed_in)) if operations.begin_commit(&id).await => {
            persist_connection(&state, signed_in)
                .await
                .map(|_| HarnessSignInResult::Connected)
        }
        Ok(_) => Ok(HarnessSignInResult::Cancelled),
        Err(error) => Err(error),
    };
    *operations.0.lock().await = None;
    result
}

#[tauri::command]
pub async fn cancel_harness_sign_in(
    operations: State<'_, HarnessSignInState>,
    attempt_id: String,
) -> R<()> {
    let id = uuid::Uuid::parse_str(&attempt_id)
        .map_err(|_| AppError::new("harness_sign_in", "Invalid Harness sign-in attempt."))?
        .to_string();
    operations.cancel_attempt(&id).await;
    Ok(())
}

pub async fn has_credentials(state: &AppState, connection_id: &str) -> R<bool> {
    Ok(
        load_tokens(state.credential_service.clone(), connection_id.to_owned())
            .await?
            .is_some(),
    )
}

async fn persist_connection(state: &AppState, signed_in: SignedIn) -> R<()> {
    let SignedIn { tokens, account_id } = signed_in;
    let connection_id = {
        let conn = state.db.lock().unwrap();
        if let Some(active) = provider_connections::get_active_by_provider(&conn, PROVIDER_ID)? {
            if active.external_account_id != account_id {
                return Err(AppError::new(
                    "harness_account_conflict",
                    "Disconnect the current Harness account before connecting another account.",
                ));
            }
        }
        provider_connections::get_by_provider_account(&conn, PROVIDER_ID, &account_id)?
            .map(|row| row.id)
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string())
    };
    store_tokens(
        state.credential_service.clone(),
        connection_id.clone(),
        &tokens,
    )
    .await?;
    let connected = provider_connections::connect(
        &state.db.lock().unwrap(),
        &provider_connections::ConnectedProvider {
            id: &connection_id,
            provider: PROVIDER_ID,
            external_account_id: &account_id,
            display_name: None,
            time_zone: None,
            connected_at_unix_ms: now_unix_ms() as i64,
        },
    );
    if let Err(error) = connected {
        delete_tokens(state.credential_service.clone(), connection_id).await?;
        return Err(error.into());
    }
    Ok(())
}

// The capability dispatcher holds the provider guard before calling adapters.
pub async fn disconnect(
    state: &AppState,
    operations: &HarnessSignInState,
    connection_id: &str,
) -> R<()> {
    operations.cancel().await;
    require_active(&state.db.lock().unwrap(), connection_id, None)?;
    delete_tokens(state.credential_service.clone(), connection_id.to_owned()).await?;
    let disconnected_at = now_unix_ms() as i64;
    let mut conn = state.db.lock().unwrap();
    let transaction = conn.transaction()?;
    crate::database::scheduled_workouts::remove_all_for_connection(
        &transaction,
        connection_id,
        disconnected_at,
    )?;
    provider_connections::mark_disconnected(&transaction, connection_id, disconnected_at)?;
    transaction.commit()?;
    Ok(())
}

pub async fn refresh(
    state: &AppState,
    connection: &provider_connections::ProviderConnectionRow,
) -> R<PlanSyncReport> {
    let result = async {
        let today =
            crate::local_date::today_at(chrono::Utc::now(), connection.time_zone.as_deref());
        let oldest = crate::local_date::shift(&today, -SYNC_LOOKBACK_DAYS)
            .ok_or_else(|| AppError::new("harness_date_range", "Invalid Harness schedule date."))?;
        let newest = crate::local_date::shift(&today, SYNC_LOOKAHEAD_DAYS)
            .ok_or_else(|| AppError::new("harness_date_range", "Invalid Harness schedule date."))?;
        let time_zone = connection
            .time_zone
            .clone()
            .or_else(|| iana_time_zone::get_timezone().ok())
            .unwrap_or_else(|| FALLBACK_TIME_ZONE.into());
        let client = HarnessClient::new(&state.harness_origin).map_err(api_error)?;
        let tokens = fresh_tokens(state, &connection.id, &client).await?;
        let workouts = match client
            .list_scheduled_workouts(&tokens, &oldest, &newest, &time_zone)
            .await
        {
            Ok(workouts) => workouts,
            Err(error) => {
                if error == HarnessError::Authentication {
                    delete_tokens(state.credential_service.clone(), connection.id.clone()).await?;
                }
                return Err(api_error(error));
            }
        };
        crate::harness_sync::persist_window(
            &mut state.db.lock().unwrap(),
            &connection.id,
            &oldest,
            &newest,
            &workouts,
            now_unix_ms() as i64,
        )
    }
    .await;
    if let Err(error) = &result {
        let _ = provider_connections::record_sync_failure(
            &state.db.lock().unwrap(),
            &connection.id,
            &error.message,
            now_unix_ms() as i64,
        );
    }
    result
}

// Schedule reads share refresh-token rotation and persistence under the
// provider guard. Do not start an API request before the rotated token is saved.
async fn fresh_tokens(state: &AppState, connection_id: &str, client: &HarnessClient) -> R<Tokens> {
    let mut tokens = load_tokens(state.credential_service.clone(), connection_id.to_owned())
        .await?
        .ok_or_else(|| api_error(HarnessError::Authentication))?;
    if tokens.needs_refresh() {
        tokens = match client.refresh(&tokens).await {
            Ok(tokens) => tokens,
            Err(error) => {
                if error == HarnessError::Authentication {
                    delete_tokens(state.credential_service.clone(), connection_id.to_owned())
                        .await?;
                }
                return Err(api_error(error));
            }
        };
        store_tokens(
            state.credential_service.clone(),
            connection_id.to_owned(),
            &tokens,
        )
        .await?;
    }
    Ok(tokens)
}

fn api_error(error: HarnessError) -> AppError {
    let (code, message) = match error {
        HarnessError::Network => ("harness_network", "Could not reach Harness. Check your connection and try again."),
        HarnessError::Authentication => ("provider_authentication", "Harness sign-in expired or was disconnected. Sign in again in Settings → Connections."),
        HarnessError::Forbidden => ("harness_forbidden", "Harness did not grant access to training plans. Sign in again and approve coaching access."),
        HarnessError::RateLimited => ("harness_rate_limited", "Harness is limiting requests. Wait before trying again."),
        HarnessError::Unavailable => ("harness_unavailable", "Harness is temporarily unavailable. Cached workouts remain available; try again later."),
        HarnessError::Protocol | HarnessError::InvalidRequest | HarnessError::ResponseTooLarge => ("harness_protocol", "Harness returned an unexpected response. Try again later."),
        HarnessError::SignInDenied => ("harness_sign_in_denied", "Harness sign-in was declined."),
        HarnessError::SignInMismatch => ("harness_sign_in_mismatch", "The Harness sign-in response did not match this attempt. Start sign-in again."),
    };
    AppError::new(code, message)
}

fn credential_user(connection_id: &str) -> String {
    format!("{PROVIDER_ID}:{connection_id}")
}

fn vault_error(_: keyring::Error) -> AppError {
    AppError::new(
        "credential_store",
        "Could not access Harness credentials in the system credential manager.",
    )
}

async fn load_tokens(service: String, connection_id: String) -> R<Option<Tokens>> {
    tauri::async_runtime::spawn_blocking(move || {
        let entry =
            keyring::Entry::new(&service, &credential_user(&connection_id)).map_err(vault_error)?;
        match entry.get_password() {
            Ok(value) => Ok(serde_json::from_str(&value).ok()),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(vault_error(error)),
        }
    })
    .await
    .map_err(|_| AppError::new("credential_store", "Could not read Harness credentials."))?
}

async fn store_tokens(service: String, connection_id: String, tokens: &Tokens) -> R<()> {
    let value = serde_json::to_string(tokens)
        .map_err(|_| AppError::new("credential_store", "Could not encode Harness credentials."))?;
    tauri::async_runtime::spawn_blocking(move || {
        keyring::Entry::new(&service, &credential_user(&connection_id))
            .and_then(|entry| entry.set_password(&value))
            .map_err(vault_error)
    })
    .await
    .map_err(|_| AppError::new("credential_store", "Could not store Harness credentials."))?
}

async fn delete_tokens(service: String, connection_id: String) -> R<()> {
    tauri::async_runtime::spawn_blocking(move || {
        let entry =
            keyring::Entry::new(&service, &credential_user(&connection_id)).map_err(vault_error)?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(vault_error(error)),
        }
    })
    .await
    .map_err(|_| AppError::new("credential_store", "Could not remove Harness credentials."))?
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn attempt(state: &HarnessSignInState, id: &str) {
        let (cancelled, _) = watch::channel(false);
        *state.0.lock().await = Some(SignInAttempt {
            id: id.into(),
            cancelled,
            committing: false,
        });
    }

    #[tokio::test]
    async fn cancellation_is_scoped_to_the_attempt_and_prevents_commit() {
        let state = HarnessSignInState::default();
        attempt(&state, "current").await;
        state.cancel_attempt("old").await;
        assert!(state.begin_commit("current").await);

        attempt(&state, "current").await;
        state.cancel_attempt("current").await;
        assert!(!state.begin_commit("current").await);
        assert!(!state.begin_commit("other").await);
    }

    #[tokio::test]
    async fn a_commit_cannot_be_cancelled_partway_through_persistence() {
        let state = HarnessSignInState::default();
        attempt(&state, "current").await;
        assert!(state.begin_commit("current").await);
        state.cancel().await;
        state.cancel_attempt("current").await;
        assert!(!*state.0.lock().await.as_ref().unwrap().cancelled.borrow());
    }

    #[test]
    fn only_authentication_failures_require_sign_in() {
        for error in [
            HarnessError::Network,
            HarnessError::Unavailable,
            HarnessError::RateLimited,
            HarnessError::Forbidden,
            HarnessError::Protocol,
        ] {
            assert_ne!(api_error(error).code, "provider_authentication");
        }
        assert_eq!(
            api_error(HarnessError::Authentication).code,
            "provider_authentication"
        );
    }

    #[test]
    fn release_builds_use_production_unless_qa_or_debug() {
        std::env::set_var(ORIGIN_OVERRIDE_ENV, "https://harness.example.test");
        assert_eq!(origin_for(QA_IDENTIFIER), "https://harness.example.test");
        assert_eq!(
            origin_for("com.trainerpro.desktop") == PRODUCTION_ORIGIN,
            !cfg!(debug_assertions)
        );
        std::env::remove_var(ORIGIN_OVERRIDE_ENV);
        assert_eq!(origin_for(QA_IDENTIFIER), PRODUCTION_ORIGIN);
    }
}
