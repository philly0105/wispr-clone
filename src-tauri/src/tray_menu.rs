use crate::history;
use tauri::menu::{Menu, MenuItem, Submenu};
use tauri::{AppHandle, Emitter, Manager};

const TRAY_ID: &str = "main";
const TRAY_RECENT_LIMIT: usize = 8;

fn truncate_label(text: &str, max: usize) -> String {
    let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max {
        flat
    } else {
        let mut s: String = flat.chars().take(max.saturating_sub(1)).collect();
        s.push('…');
        s
    }
}

/// Rebuilds the tray menu with the latest dictation history entries.
pub fn rebuild(app: &AppHandle) -> Result<(), String> {
    let open = MenuItem::with_id(app, "open", "Open Settings", true, None::<&str>)
        .map_err(|e| e.to_string())?;

    let entries = history::list();
    let recent_items: Vec<MenuItem<tauri::Wry>> = if entries.is_empty() {
        vec![MenuItem::with_id(app, "hist-empty", "(no dictations yet)", false, None::<&str>)
            .map_err(|e| e.to_string())?]
    } else {
        entries
            .iter()
            .take(TRAY_RECENT_LIMIT)
            .map(|e| {
                let label = truncate_label(&e.text, 48);
                MenuItem::with_id(app, format!("hist-{}", e.id), label, true, None::<&str>)
                    .map_err(|e| e.to_string())
            })
            .collect::<Result<Vec<_>, _>>()?
    };

    let history_menu =
        Submenu::with_id(app, "history", "Recent Dictations", true).map_err(|e| e.to_string())?;
    for item in &recent_items {
        history_menu
            .append(item)
            .map_err(|e| e.to_string())?;
    }

    let clear_hist = MenuItem::with_id(app, "clear-history", "Clear History", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)
        .map_err(|e| e.to_string())?;

    let menu = Menu::with_items(app, &[&open, &history_menu, &clear_hist, &quit])
        .map_err(|e| e.to_string())?;

    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        tray.set_menu(Some(menu)).map_err(|e| e.to_string())?;
    }

    Ok(())
}

pub fn handle_menu_event(app: &AppHandle, id: &str) {
    if id == "open" {
        if let Some(w) = app.get_webview_window("settings") {
            let _ = w.show();
            let _ = w.set_focus();
        }
        return;
    }

    if id == "quit" {
        app.exit(0);
        return;
    }

    if id == "clear-history" {
        let _ = history::clear();
        let _ = rebuild(app);
        let _ = app.emit("history-updated", ());
        return;
    }

    if let Some(entry_id) = id.strip_prefix("hist-") {
        if let Some(entry) = history::list().into_iter().find(|e| e.id == entry_id) {
            if let Err(e) = crate::paste::copy_text(&entry.text) {
                eprintln!("Tray copy error: {e}");
            }
        }
    }
}