#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! NeoHtop - A modern system monitor built with Tauri
//!
//! This is the main entry point for the application. It sets up the Tauri
//! application, initializes plugins, and configures window effects.

mod commands;
mod companion;
mod desktop;
mod gpu;
mod monitoring;
mod native_icons;
mod preferences;
mod sampling;
mod state;
#[cfg(target_os = "windows")]
mod taskman;
mod telemetry;
mod ui;

use state::AppState;
#[cfg(target_os = "windows")]
use tauri::Emitter;
use tauri::Manager;

/// Main entry point for the application
///
/// # Panics
///
/// Will panic if:
/// - Unable to create the main window
/// - Failed to apply window effects
/// - Failed to initialize the application state
fn main() {
    #[cfg(target_os = "linux")]
    if std::env::var("XDG_SESSION_TYPE").unwrap_or_default() == "wayland" {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }

    #[cfg(target_os = "windows")]
    taskman::wait_for_previous();

    let builder = tauri::Builder::default();
    // Must be the first plugin. A second start brings this copy to the front, on the tab it asked for.
    #[cfg(target_os = "windows")]
    let builder = builder
        .plugin(tauri_plugin_single_instance::init(|app, arguments, _| {
            let _ = companion::open_main(app);
            if let Some(tab) = taskman::tab_argument(&arguments) {
                let _ = app.emit_to("main", "open-tab", tab);
            }
        }))
        .manage(taskman::TaskManager::default());
    builder
        .setup(|app| {
            let window = app.get_webview_window("main").unwrap();
            ui::setup_window_effects(&window).expect("Failed to apply window effects");
            desktop::setup(app.handle())?;
            Ok(())
        })
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_os::init())
        .manage(AppState::new())
        .manage(preferences::Preferences::default())
        .manage(telemetry::Telemetry::default())
        .manage(desktop::DesktopState::default())
        .manage(std::sync::Mutex::new(companion::CompanionState::default()))
        .on_window_event(companion::window_event)
        .invoke_handler(tauri::generate_handler![
            ui::window::set_liquid_glass,
            telemetry::track_usage,
            telemetry::analytics_configured,
            preferences::read_preferences,
            preferences::update_preferences,
            desktop::open_settings,
            desktop::settings_pane,
            desktop::open_about,
            commands::get_processes,
            commands::get_process_icons,
            commands::kill_process,
            sampling::get_overview,
            sampling::set_monitor_paused,
            sampling::set_monitor_interval,
            companion::configure_companion,
            companion::show_companion,
            companion::hide_companion,
            companion::open_main_window,
            companion::quit_app,
            #[cfg(target_os = "windows")]
            taskman::tm_elevated,
            #[cfg(target_os = "windows")]
            taskman::tm_restart_elevated,
            #[cfg(target_os = "windows")]
            taskman::tm_start_tab,
            #[cfg(target_os = "windows")]
            taskman::processes::tm_processes,
            #[cfg(target_os = "windows")]
            taskman::actions::tm_process_action,
            #[cfg(target_os = "windows")]
            taskman::actions::tm_run,
            #[cfg(target_os = "windows")]
            taskman::extras::tm_wait_chains,
            #[cfg(target_os = "windows")]
            taskman::extras::tm_always_on_top,
            #[cfg(target_os = "windows")]
            taskman::startup::tm_startup_action,
            #[cfg(target_os = "windows")]
            taskman::startup::tm_bios_time,
            #[cfg(target_os = "windows")]
            taskman::users::tm_send_message,
            #[cfg(target_os = "windows")]
            taskman::processes::tm_performance,
            #[cfg(target_os = "windows")]
            taskman::hardware::tm_hardware,
            #[cfg(target_os = "windows")]
            taskman::history::tm_history,
            #[cfg(target_os = "windows")]
            taskman::startup::tm_startup,
            #[cfg(target_os = "windows")]
            taskman::startup::tm_set_startup,
            #[cfg(target_os = "windows")]
            taskman::users::tm_users,
            #[cfg(target_os = "windows")]
            taskman::users::tm_user_action,
            #[cfg(target_os = "windows")]
            taskman::services::tm_services,
            #[cfg(target_os = "windows")]
            taskman::services::tm_service_action,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen {
                has_visible_windows,
                ..
            } = event
            {
                // Reactivating the app must not steal focus from Settings or About.
                // Restore the monitor when all document windows are hidden instead.
                let auxiliary_visible = ["settings", "about"].iter().any(|label| {
                    app.get_webview_window(label)
                        .is_some_and(|window| window.is_visible().unwrap_or(false))
                });
                if !has_visible_windows || !auxiliary_visible {
                    let _ = companion::open_main(app);
                }
            }
            #[cfg(target_os = "windows")]
            if let tauri::RunEvent::Exit = event {
                taskman::stop_network_trace();
            }
            #[cfg(not(target_os = "macos"))]
            let _ = (app, event);
        });
}
