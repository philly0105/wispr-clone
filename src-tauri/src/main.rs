#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::Arc;
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    Manager,
};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
use wispr_clone_lib::{on_hotkey_press, on_hotkey_release, AppState};

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_notification::init())
        .manage(Arc::new(AppState::new()))
        .invoke_handler(tauri::generate_handler![
            wispr_clone_lib::commands::get_config,
            wispr_clone_lib::commands::save_config,
            wispr_clone_lib::commands::check_model_exists,
            wispr_clone_lib::commands::download_model,
            wispr_clone_lib::commands::list_input_devices,
        ])
        .setup(|app| {
            // Tray menu
            let open = MenuItem::with_id(app, "open", "Open Settings", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &quit])?;

            TrayIconBuilder::new()
                // Embed the icon at compile time so the tray is never invisible,
                // even if the window-icon lookup returns nothing at runtime.
                .icon(tauri::include_image!("icons/32x32.png"))
                .menu(&menu)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open" => {
                        if let Some(w) = app.get_webview_window("settings") {
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .build(app)?;

            if let Some(settings_win) = app.get_webview_window("settings") {
                let settings_win_clone = settings_win.clone();
                settings_win.on_window_event(move |event| {
                    if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        let _ = settings_win_clone.hide();
                    }
                });
            }

            // Position overlay at bottom-center of primary monitor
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

            let shortcut = Shortcut::new(
                Some(Modifiers::CONTROL | Modifiers::SHIFT),
                Code::Space,
            );

            if let Err(e) = app.global_shortcut().on_shortcut(
                shortcut,
                |app, _shortcut, event| {
                    match event.state {
                        ShortcutState::Pressed => on_hotkey_press(app),
                        ShortcutState::Released => on_hotkey_release(app),
                        _ => {}
                    }
                },
            ) {
                eprintln!("Failed to register hotkey: {e}");
            }

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("Error running Tauri app");
}
