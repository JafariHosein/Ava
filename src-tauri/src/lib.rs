//! Ava — lightweight offline Persian dictation with TinyASR.

mod audio;
mod commands;
mod config;
mod decode;
mod dictation;
mod engine;
mod history;
mod hotkey;
mod overlay;
mod runtime;
mod typing;

use crate::config::{load_settings, Paths};
use crate::engine::EngineHandle;
use crate::history::HistoryStore;
use crate::runtime::{detect_platform, Runtime};
use std::time::Duration;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WindowEvent};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_global_shortcut::ShortcutState;

/// Show, unminimize and focus the settings window (used by the tray and single-instance hooks).
pub fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let open_item = MenuItem::with_id(app, "open", "باز کردن آوا", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, "quit", "خروج", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open_item, &separator, &quit_item])?;

    TrayIconBuilder::with_id("ava-tray")
        .icon(tauri::image::Image::from_bytes(include_bytes!(
            "../icons/32x32.png"
        ))?)
        .tooltip("آوا — با صدا تایپ کن")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_main_window(app),
            // Exit directly: joining audio level threads on the main thread could block on the
            // event loop that delivers their last frame. The OS reclaims all threads on exit.
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        })
        .build(app)?;

    Ok(())
}

pub fn run() {
    let shortcut_plugin = tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|_app, _shortcut, event| {
            crate::dictation::dispatch_hotkey(event.state == ShortcutState::Pressed);
        })
        .build();

    // global-hotkey needs an X server. On a Linux session without XWayland the plugin is
    // skipped so the app still starts and offers clipboard/typing fallbacks.
    let has_x11 = !cfg!(target_os = "linux") || std::env::var_os("DISPLAY").is_some();

    let mut builder = tauri::Builder::default()
        // single-instance must be the first plugin registered.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main_window(app);
        }))
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .arg("--hidden")
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build());
    if has_x11 {
        builder = builder.plugin(shortcut_plugin);
    }

    builder
        .setup(|app| {
            let handle = app.handle().clone();
            let paths = Paths::resolve(&handle)?;
            let settings = load_settings(&paths.settings_file);
            let history = HistoryStore::load(&paths.history_file);
            let engine = EngineHandle::spawn(handle.clone(), paths.models_dir.clone());
            let platform = detect_platform();
            let settings_at_startup = settings.clone();

            app.manage(Runtime::new(paths, settings, history, engine, platform));
            dictation::init_dispatcher(&handle)?;
            hotkey::spawn_modifier_monitor(handle.clone());
            overlay::prepare_overlay(&handle);
            setup_tray(&handle)?;

            let startup_hidden = std::env::args().any(|arg| arg == "--hidden");
            if !startup_hidden {
                show_main_window(&handle);
            }

            // Keep the login entry pointing at the current executable when autostart is on.
            if settings_at_startup.launch_at_startup {
                if let Err(err) = handle.autolaunch().enable() {
                    eprintln!("[ava] could not refresh autostart entry: {err}");
                }
            }

            // Registration blocks while dispatching to the main thread, so wait until the
            // event loop is running and never call it from inside setup directly.
            let hotkey_handle = handle.clone();
            std::thread::Builder::new()
                .name("ava-hotkey-init".into())
                .spawn(move || {
                    std::thread::sleep(Duration::from_millis(120));
                    hotkey::register_initial(&hotkey_handle);
                })?;

            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" {
                // Ava is a compact panel, not a full-screen app: if the window manager
                // maximizes it anyway (snap shortcut, edge drag, ...), put it back at once.
                if matches!(event, WindowEvent::Resized(_)) && window.is_maximized().unwrap_or(false) {
                    let _ = window.unmaximize();
                }
                if let WindowEvent::CloseRequested { api, .. } = event {
                    // Closing the settings window hides it to the tray; use the tray menu
                    // or the quit action to exit the app.
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap,
            commands::hide_to_tray,
            commands::set_hotkey,
            commands::set_hotkey_capture,
            commands::set_preferences,
            commands::list_history,
            commands::delete_history,
            commands::clear_history,
            commands::copy_history,
            commands::retype_history,
            commands::list_microphones,
            commands::start_mic_test,
            commands::stop_mic_test,
            commands::lab_record_start,
            commands::lab_record_stop,
            commands::lab_cancel_recording,
            commands::lab_import_file,
            commands::lab_get_clip,
            commands::lab_clear_clip,
            commands::lab_transcribe,
            commands::copy_text,
            commands::overlay_snapshot,
            commands::open_external,
            commands::open_config_dir,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Ava");
}
