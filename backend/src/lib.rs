//! TrainerPro backend: the Tauri host, application orchestration, and I/O
//! adapters. Reusable domain, device, and provider protocols live in workspace crates.
//!
//! The binary calls [`run`]. Integration tests in `backend/tests/` build the
//! same application state with [`manage_state`] on Tauri's mock runtime and
//! invoke the public commands by their IPC names.

mod app_error;
mod app_state;
pub mod commands;
mod controller;
mod database;
mod device_hub;
mod device_owner;
mod garmin_sync;
mod garmin_workouts;
mod harness_sync;
mod heart_rate_monitor;
mod legacy_provider_cleanup;
mod local_date;
mod logging;
mod next_up;
mod player_runtime;
mod trainer;
mod whatsonzwift_source;
mod workout_planner_source;
mod workout_sources;

use std::path::PathBuf;

use tauri::{AppHandle, Manager, Runtime};
use tp_integrations::garmin::GarminEndpoints;

use crate::app_state::AppState;

const DATABASE_FILE_NAME: &str = "trainerpro.sqlite3";

/// Where one application instance keeps its data and reaches its providers.
pub struct AppEnvironment {
    pub data_dir: PathBuf,
    /// OS credential-vault service name for provider credentials.
    pub credential_service: String,
    pub harness_origin: String,
    pub garmin_endpoints: GarminEndpoints,
}

/// Open the database, build the device hub, register every managed state the
/// commands read, start the device event forwarders, and begin saved-device
/// recovery. Window coupling, which needs real windows, stays in [`run`].
pub fn manage_state<R: Runtime>(
    app: &AppHandle<R>,
    environment: AppEnvironment,
) -> Result<(), Box<dyn std::error::Error>> {
    std::fs::create_dir_all(&environment.data_dir)?;
    let conn = database::open(&environment.data_dir.join(DATABASE_FILE_NAME))?;
    let hub = device_hub::DeviceHub::new(database::devices::controller_source(&conn));
    app.manage(commands::garmin::GarminSignInState::default());
    app.manage(commands::harness::HarnessSignInState::default());
    app.manage(commands::providers::ProviderOperations::default());
    app.manage(commands::providers::ActivityTransfers::default());
    app.manage(AppState {
        db: std::sync::Mutex::new(conn),
        data_dir: environment.data_dir,
        credential_service: environment.credential_service,
        harness_origin: environment.harness_origin,
        garmin_endpoints: environment.garmin_endpoints,
        hub,
        player: tokio::sync::Mutex::new(None),
        planner_cache: std::sync::Mutex::new(Vec::new()),
        planner_previews: std::sync::Mutex::new(std::collections::HashMap::new()),
        woz_collections: std::sync::Mutex::new(None),
        woz_cache: std::sync::Mutex::new(std::collections::HashMap::new()),
    });
    app.state::<AppState>()
        .hub
        .start_event_forwarders(app.clone());
    legacy_provider_cleanup::spawn(app.clone());
    device_hub::spawn_startup_reconnect(app.clone());
    Ok(())
}

/// Registers TrainerPro's plugins and IPC commands. The application and the
/// backend scenario tests share it, so tests exercise the production command
/// list.
pub fn register<Rt: Runtime>(builder: tauri::Builder<Rt>) -> tauri::Builder<Rt> {
    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            commands::workout::import_workout,
            commands::workout::create_workout,
            commands::workout::update_workout,
            commands::workout::list_workouts,
            commands::workout::delete_workout,
            commands::workout::get_workout_detail,
            commands::next_up::list_next_up,
            commands::device::start_scan,
            commands::device::connect_device,
            commands::device::disconnect_device,
            commands::device::forget_device,
            commands::device::get_device_state,
            commands::device::set_controller_source,
            commands::player::load_workout,
            commands::player::start_ride,
            commands::player::pause_ride,
            commands::player::resume_ride,
            commands::player::skip_segment,
            commands::player::go_to_segment,
            commands::player::get_ride_trace,
            commands::player::set_intensity,
            commands::player::set_erg,
            commands::player::end_ride,
            commands::player::clear_ride,
            commands::player::get_player_state,
            commands::player::get_player_workout_profile,
            commands::mini_hud::open_mini_hud,
            commands::mini_hud::close_mini_hud,
            commands::mini_hud::hide_mini_hud,
            commands::mini_hud::set_mini_hud_layout,
            commands::providers::list_provider_connections,
            commands::providers::refresh_provider_plans,
            commands::providers::disconnect_provider,
            commands::providers::upload_activity,
            commands::providers::open_activity_import,
            commands::garmin::browser::connect_garmin,
            commands::garmin::browser::cancel_garmin_sign_in,
            commands::harness::connect_harness,
            commands::harness::cancel_harness_sign_in,
            commands::activity_history::list_activities,
            commands::activity_history::delete_activity,
            commands::activity_history::save_fit_as,
            commands::activity_history::reveal_fit,
            commands::activity_history::get_activity_recording,
            commands::activity_history::save_ride_image,
            commands::settings::get_settings,
            commands::settings::update_settings,
            logging::trace_frontend,
            workout_planner_source::source_test,
            workout_planner_source::planner_cached,
            workout_planner_source::planner_list,
            workout_planner_source::planner_ride,
            workout_planner_source::planner_open_editor,
            workout_planner_source::planner_preview,
            whatsonzwift_source::woz_collections,
            whatsonzwift_source::woz_workouts,
            whatsonzwift_source::woz_ride,
            whatsonzwift_source::woz_open_page,
        ])
}

pub fn run() {
    register(tauri::Builder::default())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            let log_dir = app.path().app_log_dir()?;
            std::fs::create_dir_all(&data_dir)?;
            logging::init(&log_dir)?;
            let identifier = app.config().identifier.clone();
            manage_state(
                app.handle(),
                AppEnvironment {
                    data_dir,
                    credential_service: format!("{identifier}.provider-credentials"),
                    harness_origin: commands::harness::origin_for(&identifier),
                    garmin_endpoints: GarminEndpoints::production(),
                },
            )?;
            commands::mini_hud::couple_windows(app.handle());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building TrainerPro")
        .run(|_app, _event| {
            #[cfg(target_os = "macos")]
            commands::mini_hud::on_run_event(_app, &_event);
        });
}
