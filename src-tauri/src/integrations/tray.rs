//! The icon in the notification area.

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

use super::windows::show_main;
use crate::player::PlayerState;
use crate::settings::Settings;
use crate::App;

const ID: &str = "tray";

struct PlayItem(MenuItem<Wry>);

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "Open Audify", true, None::<&str>)?;
    let play = MenuItem::with_id(app, "play", "Play", true, None::<&str>)?;
    let next = MenuItem::with_id(app, "next", "Next", true, None::<&str>)?;
    let previous = MenuItem::with_id(app, "previous", "Previous", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &show,
            &PredefinedMenuItem::separator(app)?,
            &play,
            &next,
            &previous,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;
    app.manage(PlayItem(play));

    let mut builder = TrayIconBuilder::with_id(ID)
        .tooltip("Audify")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            let player = app.state::<App>().player.clone();
            match event.id().as_ref() {
                "show" => show_main(app),
                "play" => player.toggle(),
                "next" => player.next(),
                "previous" => player.previous(),
                "quit" => app.exit(0),
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

/// The icon is only there when a setting makes use of it.
pub fn sync(app: &AppHandle, settings: &Settings) {
    if let Some(tray) = app.tray_by_id(ID) {
        let _ = tray.set_visible(settings.close_to_tray || settings.minimize_to_tray);
    }
}

pub fn update(app: &AppHandle, state: &PlayerState) {
    let Some(tray) = app.tray_by_id(ID) else { return };
    let text = match &state.track {
        // Windows cuts tooltips off at 127 characters.
        Some(t) => format!("{} – {}", t.title, t.artist).chars().take(120).collect(),
        None => "Audify".to_string(),
    };
    let _ = tray.set_tooltip(Some(text));
    let _ = app.state::<PlayItem>().0.set_text(if state.playing { "Pause" } else { "Play" });
}
