//! Shared pipeline for workout *sources* (the plugin layer).
//!
//! A source is any provider of ridable workouts: the local library,
//! whatsonzwift.com, or future connectors. Sources normalize into WorkoutSpec,
//! then share provenance and player-loading behavior.

use tauri::{AppHandle, Runtime, State};
use tp_core::workout_spec::WorkoutSpec;

use crate::app_error::AppError;
use crate::app_state::AppState;
use crate::commands::player;
use crate::database::workout_definitions as definition_db;
use crate::player_runtime::PlayerState;

/// Already-normalized WorkoutSpec → catalog entry → loaded player.
pub async fn ride_from_definition<Rt: Runtime>(
    app: AppHandle<Rt>,
    state: &State<'_, AppState>,
    definition: &WorkoutSpec,
    origin: &str,
    origin_ref: &str,
) -> Result<PlayerState, AppError> {
    // Reject unsupported execution before changing the catalog cache.
    definition.compile()?;
    let json = definition.to_json_pretty()?;
    let id = {
        let mut conn = state.db.lock().unwrap();
        definition_db::save_catalog_entry(
            &mut conn,
            &definition_db::ProviderWorkoutDefinition {
                id: &uuid::Uuid::new_v4().to_string(),
                tpw_json: &json,
                origin,
                origin_id: None,
                origin_ref,
                synced_at_unix_ms: crate::app_state::now_unix_ms() as i64,
            },
        )?
    };
    player::load_workout_into_player(app, state, &id, None).await
}
