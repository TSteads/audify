use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::library::Track;
use crate::App;

/// Announces a new song, unless the player is already in view.
pub fn song_started(app: &AppHandle, track: &Track) {
    if !app.state::<App>().settings.get().notifications {
        return;
    }
    let in_view = app
        .webview_windows()
        .values()
        .any(|w| w.is_focused().unwrap_or(false) && w.is_visible().unwrap_or(false));
    if in_view {
        return;
    }
    let body = match &track.album {
        Some(album) => format!("{}\n{album}", track.artist),
        None => track.artist.clone(),
    };
    if let Err(error) = app.notification().builder().title(&track.title).body(body).show() {
        log::warn!("could not show a notification: {error}");
    }
}
