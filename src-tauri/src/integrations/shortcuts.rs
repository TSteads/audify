//! Shortcuts that work from anywhere in Windows. Shortcuts inside the app are
//! handled by the interface.

use std::collections::HashMap;
use std::str::FromStr;

use parking_lot::Mutex;
use tauri::plugin::TauriPlugin;
use tauri::{AppHandle, Emitter, Manager, Wry};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use super::windows::{show_main, toggle_mini};
use crate::settings::Settings;
use crate::App;

const SEEK_STEP: f64 = 5.0;

/// Registered shortcut id to action name.
#[derive(Default)]
struct Registered(Mutex<HashMap<u32, String>>);

pub fn plugin() -> TauriPlugin<Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, shortcut, event| {
            if event.state() != ShortcutState::Pressed {
                return;
            }
            let action = app
                .try_state::<Registered>()
                .and_then(|r| r.0.lock().get(&shortcut.id()).cloned());
            if let Some(action) = action {
                // Leave the main thread, as actions may touch the database.
                let app = app.clone();
                std::thread::spawn(move || run(&app, &action));
            }
        })
        .build()
}

fn run(app: &AppHandle, action: &str) {
    let player = app.state::<App>().player.clone();
    match action {
        "playPause" => player.toggle(),
        "next" => player.next(),
        "previous" => player.previous(),
        "volumeUp" => player.change_volume(0.05),
        "volumeDown" => player.change_volume(-0.05),
        "seekForward" => player.seek_by(SEEK_STEP),
        "seekBack" => player.seek_by(-SEEK_STEP),
        "mute" => player.toggle_mute(),
        "shuffle" => player.toggle_shuffle(),
        "repeat" => player.cycle_repeat(),
        "like" => {
            if let Err(error) = crate::commands::toggle_like_current(app) {
                log::error!("could not like the song: {error}");
            }
        }
        "miniPlayer" => {
            let _ = toggle_mini(app);
        }
        // The pages, search and the queue live in the main window.
        other => {
            show_main(app);
            let _ = app.emit("action", other);
        }
    }
}

/// Replaces all registered shortcuts with those in the settings.
pub fn register(app: &AppHandle, settings: &Settings) {
    if app.try_state::<Registered>().is_none() {
        app.manage(Registered::default());
    }
    let shortcuts = app.global_shortcut();
    let _ = shortcuts.unregister_all();
    let mut registered = HashMap::new();
    let mut taken = Vec::new();
    for (action, shortcut) in &settings.shortcuts {
        if shortcut.global.is_empty() {
            continue;
        }
        let result = Shortcut::from_str(&shortcut.global)
            .map_err(|e| e.to_string())
            .and_then(|s| shortcuts.register(s).map(|()| s.id()).map_err(|e| e.to_string()));
        match result {
            Ok(id) => {
                registered.insert(id, action.clone());
            }
            Err(error) => {
                log::warn!("global shortcut {} failed: {error}", shortcut.global);
                taken.push(shortcut.global.clone());
            }
        }
    }
    *app.state::<Registered>().0.lock() = registered;
    if !taken.is_empty() {
        crate::problem(
            app,
            format!("Windows or another app already uses {}. Choose a different global shortcut.", taken.join(", ")),
        );
    }
}
