//! Window behaviour: the tray, the mini player and starting with Windows.

use std::path::Path;

use tauri::webview::NewWindowResponse;
use tauri::{AppHandle, CloseRequestApi, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder, Window};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_opener::OpenerExt;

use super::tray;
use crate::error::Result;
use crate::online::player_page;
use crate::settings::Settings;
use crate::App;

pub const AUTOSTART_FLAG: &str = "--autostart";
/// The first three are what Tauri sets by itself. Without the last, the players
/// of the services would answer the media keys as well as Audify.
const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,HardwareMediaKeyHandling \
     --autoplay-policy=no-user-gesture-required";
const MINI: &str = "mini";
const MINI_POSITION: &str = "mini-position";

fn settings(app: &AppHandle) -> Option<Settings> {
    app.try_state::<App>().map(|state| state.settings.get())
}

/// Creates the main window, which stays hidden until its content is ready.
pub fn create_main(app: &AppHandle, player_page: &Path) -> Result<()> {
    let config = app.config().app.windows.iter().find(|w| w.label == "main");
    let Some(config) = config else { return Ok(()) };
    let opener = app.clone();
    let window = WebviewWindowBuilder::from_config(app, config)?
        .additional_browser_args(BROWSER_ARGS)
        // Links inside the players of the services belong in the browser.
        .on_new_window(move |url, _| {
            if matches!(url.scheme(), "http" | "https") {
                let _ = opener.opener().open_url(url, None::<&str>);
            }
            NewWindowResponse::Deny
        })
        .build()?;
    player_page::serve(&window, player_page)
}

pub fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
    if let Some(settings) = settings(app) {
        tray::sync(app, &settings);
    }
}

/// Called once the interface has drawn its first frame, which avoids showing
/// an empty window.
pub fn reveal(app: &AppHandle) {
    let settings = settings(app).unwrap_or_default();
    let started_by_windows = std::env::args().any(|a| a == AUTOSTART_FLAG);
    if !(started_by_windows && settings.start_minimized) {
        return show_main(app);
    }
    if settings.close_to_tray || settings.minimize_to_tray {
        return; // Stay in the tray.
    }
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.minimize();
        let _ = window.show();
        let _ = window.minimize();
    }
}

pub fn on_close(window: &Window, api: &CloseRequestApi) {
    let app = window.app_handle();
    match window.label() {
        "main" => {
            if settings(app).is_some_and(|s| s.close_to_tray) {
                api.prevent_close();
                let _ = window.hide();
            } else {
                app.exit(0);
            }
        }
        MINI => {
            remember_mini_position(app);
            show_main(app);
        }
        _ => {}
    }
}

pub fn on_resize(window: &Window) {
    if window.label() == "main"
        && window.is_minimized().unwrap_or(false)
        && settings(window.app_handle()).is_some_and(|s| s.minimize_to_tray)
    {
        let _ = window.hide();
    }
}

pub fn open_mini(app: &AppHandle) -> Result<()> {
    if let Some(window) = app.get_webview_window(MINI) {
        window.set_focus()?;
        return Ok(());
    }
    let window = WebviewWindowBuilder::new(app, MINI, WebviewUrl::App("index.html".into()))
        // Windows of one app have to agree on these.
        .additional_browser_args(BROWSER_ARGS)
        .title("Audify mini player")
        .inner_size(340.0, 132.0)
        .resizable(false)
        .maximizable(false)
        .decorations(false)
        .shadow(true)
        .always_on_top(true)
        .background_color(tauri::window::Color(21, 24, 27, 255))
        .build()?;
    if let Some(position) = saved_mini_position(app, &window) {
        let _ = window.set_position(position);
    }
    if let Some(main) = app.get_webview_window("main") {
        main.hide()?;
    }
    Ok(())
}

pub fn close_mini(app: &AppHandle) -> Result<()> {
    if let Some(window) = app.get_webview_window(MINI) {
        window.close()?;
    } else {
        show_main(app);
    }
    Ok(())
}

pub fn toggle_mini(app: &AppHandle) -> Result<()> {
    if app.get_webview_window(MINI).is_some() {
        close_mini(app)
    } else {
        open_mini(app)
    }
}

fn remember_mini_position(app: &AppHandle) {
    let position = app.get_webview_window(MINI).and_then(|w| w.outer_position().ok());
    if let (Some(position), Some(state)) = (position, app.try_state::<App>()) {
        let _ = state.db.set_state(MINI_POSITION, &format!("{},{}", position.x, position.y));
    }
}

/// The last position, if it is still on a connected screen.
fn saved_mini_position(
    app: &AppHandle,
    window: &tauri::WebviewWindow,
) -> Option<PhysicalPosition<i32>> {
    let saved = app.try_state::<App>()?.db.get_state(MINI_POSITION).ok()??;
    let (x, y) = saved.split_once(',')?;
    let (x, y) = (x.parse::<i32>().ok()?, y.parse::<i32>().ok()?);
    let visible = window.available_monitors().ok()?.iter().any(|m| {
        let (p, s) = (m.position(), m.size());
        x >= p.x - 20
            && y >= p.y - 20
            && x + 120 < p.x + s.width as i32
            && y + 60 < p.y + s.height as i32
    });
    visible.then_some(PhysicalPosition::new(x, y))
}

pub fn sync_autostart(app: &AppHandle, settings: &Settings) {
    // Windows would start Audify without that folder.
    if crate::moved_dir().is_some() {
        return;
    }
    let manager = app.autolaunch();
    let enabled = manager.is_enabled().unwrap_or(false);
    let result = match (settings.autostart, enabled) {
        (true, false) => manager.enable(),
        (false, true) => manager.disable(),
        _ => return,
    };
    if let Err(error) = result {
        log::error!("could not change autostart: {error}");
        crate::problem(app, format!("Starting with Windows could not be changed: {error}"));
    }
}
