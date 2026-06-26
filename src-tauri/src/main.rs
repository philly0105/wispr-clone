#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::Arc;
use tauri::Manager;
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
use wispr_clone_lib::{on_hotkey_press, on_hotkey_release, parakeet, tray_menu, AppState};

fn main() {
    tauri::Builder::default()
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    let state = app.state::<Arc<AppState>>();
                    let config = state.config.lock();
                    let current_shortcut_str = &config.shortcut;
                    let parsed_shortcut: Result<Shortcut, _> = current_shortcut_str.parse();
                    let matches = match parsed_shortcut {
                        Ok(ref p) => shortcut == p,
                        Err(_) => {
                            let default_s = Shortcut::new(
                                Some(Modifiers::CONTROL | Modifiers::SHIFT),
                                Code::Space,
                            );
                            shortcut == &default_s
                        }
                    };

                    if matches {
                        let toggle_shortcut = config.toggle_shortcut;
                        drop(config);

                        match event.state {
                            ShortcutState::Pressed => {
                                if toggle_shortcut {
                                    let is_recording = *state.recording.lock();
                                    if is_recording {
                                        on_hotkey_release(app);
                                    } else {
                                        on_hotkey_press(app);
                                    }
                                } else {
                                    on_hotkey_press(app);
                                }
                            }
                            ShortcutState::Released => {
                                if !toggle_shortcut {
                                    on_hotkey_release(app);
                                }
                            }
                            _ => {}
                        }
                    }
                })
                .build(),
        )
        .plugin(tauri_plugin_notification::init())
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .app_name("Wispr Clone")
                .build(),
        )
        .manage(Arc::new(AppState::new()))
        .invoke_handler(tauri::generate_handler![
            wispr_clone_lib::commands::get_config,
            wispr_clone_lib::commands::save_config,
            wispr_clone_lib::commands::check_model_exists,
            wispr_clone_lib::commands::download_model,
            wispr_clone_lib::commands::list_input_devices,
            wispr_clone_lib::commands::list_models,
            wispr_clone_lib::commands::get_models_disk_usage,
            wispr_clone_lib::commands::delete_model,
            wispr_clone_lib::commands::get_history,
            wispr_clone_lib::commands::delete_history_entry,
            wispr_clone_lib::commands::clear_history,
            wispr_clone_lib::commands::repaste_text,
            wispr_clone_lib::commands::copy_to_clipboard,
        ])
        .setup(|app| {
            use tauri::tray::TrayIconBuilder;

            TrayIconBuilder::with_id("main")
                .icon(tauri::include_image!("icons/32x32.png"))
                .on_menu_event(|app, event| tray_menu::handle_menu_event(app, event.id.as_ref()))
                .build(app)?;

            let _ = tray_menu::rebuild(&app.handle());

            if let Some(settings_win) = app.get_webview_window("settings") {
                let settings_win_clone = settings_win.clone();
                settings_win.on_window_event(move |event| {
                    if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        let _ = settings_win_clone.hide();
                    }
                });
            }

            if let Some(overlay) = app.get_webview_window("overlay") {
                if let Some(monitor) = overlay.primary_monitor()? {
                    let screen = monitor.size();
                    let win_w = 280_u32;
                    let win_h = 56_u32;
                    let x = (screen.width / 2).saturating_sub(win_w / 2) as i32;
                    let y = (screen.height).saturating_sub(win_h + 80) as i32;
                    overlay.set_position(tauri::PhysicalPosition::new(x, y))?;
                }
            }

            let state = app.state::<Arc<AppState>>();
            let (shortcut_str, launch_at_login) = {
                let config = state.config.lock();
                (config.shortcut.clone(), config.launch_at_login)
            };

            let shortcut = shortcut_str.parse::<Shortcut>().unwrap_or_else(|_| {
                Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::Space)
            });

            if let Err(e) = app.global_shortcut().register(shortcut) {
                eprintln!("Failed to register hotkey '{shortcut_str}': {e}");
            }

            use tauri_plugin_autostart::ManagerExt;
            if launch_at_login {
                if let Err(e) = app.autolaunch().enable() {
                    eprintln!("Failed to enable launch at login: {e}");
                }
            }

            parakeet::prewarm(app.handle().clone());

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("Error running Tauri app");
}