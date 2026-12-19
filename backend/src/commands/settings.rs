//! Profile and settings IPC commands.

use tauri::State;

use crate::app_error::AppError;
use crate::app_state::{AppState, Settings};
use crate::player_runtime::PlayerCommand;

type R<T> = Result<T, AppError>;

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> R<Settings> {
    Ok(state.settings())
}

#[tauri::command]
pub async fn update_settings(state: State<'_, AppState>, settings: Settings) -> R<Settings> {
    state.save_settings(&settings)?;
    // A ride reads its settings when it loads, except the nagger: the rider
    // must be able to silence it at once. Reading back under the player lock
    // means the last of several updates to arrive is also the one that wins.
    let player = state.player.lock().await;
    let saved = state.settings();
    if let Some(handle) = player.as_ref() {
        // A finished ride has no runtime left to tell.
        let _ = handle
            .command_tx
            .send(PlayerCommand::SetCadenceNag(saved.cadence_nag.clone()))
            .await;
    }
    Ok(saved)
}
