//! Audify: a local-first music player.
//!
//! `audio` plays files, `library` and `playlists` own the data, `player`
//! connects them, `integrations` talks to Windows, and `commands` exposes it
//! all to the interface.

mod audio;
mod commands;
mod db;
mod error;
mod imports;
mod integrations;
mod jobs;
mod library;
mod online;
mod player;
mod playlists;
mod settings;

use std::path::PathBuf;
use std::sync::Arc;

use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, RunEvent, WindowEvent};

use db::Db;
use imports::{Imports, Notice as ImportNotice};
use integrations::{media_controls, notifications, shortcuts, tray, windows};
use jobs::Jobs;
use library::import::Job;
use library::artwork::ArtworkStore;
use online::accounts::Accounts;
use player::{Notice, Player};
use settings::{AutoScan, SettingsStore};

/// Shared application state, available to every command.
pub struct App {
    pub db: Arc<Db>,
    pub settings: Arc<SettingsStore>,
    pub artwork: ArtworkStore,
    pub player: Arc<Player>,
    pub jobs: Jobs,
    pub imports: Arc<Imports>,
    pub accounts: Arc<Accounts>,
    /// Only one waveform is computed at a time.
    pub waveform_lock: Mutex<()>,
}

/// Tells the interface which kinds of data to load again.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryChange {
    /// Songs were added, removed or edited.
    pub tracks: bool,
    /// Playlists or folders changed.
    pub playlists: bool,
    /// Play counts and history changed.
    pub history: bool,
    /// Likes changed.
    pub liked: bool,
}

impl LibraryChange {
    pub const NONE: Self = Self { tracks: false, playlists: false, history: false, liked: false };
    pub const TRACKS: Self = Self { tracks: true, playlists: true, history: true, liked: true };
    pub const PLAYLISTS: Self = Self { playlists: true, ..Self::NONE };
    pub const HISTORY: Self = Self { history: true, ..Self::NONE };
    pub const LIKED: Self = Self { liked: true, ..Self::NONE };
}

pub fn library_changed(app: &AppHandle, change: LibraryChange) {
    let _ = app.emit("library", change);
}

/// Shows a message in the interface.
pub fn problem(app: &AppHandle, message: impl Into<String>) {
    let _ = app.emit("problem", message.into());
}

/// `AUDIFY_DATA_DIR` moves everything, for portable use and for testing.
fn data_dir(app: &AppHandle) -> tauri::Result<(PathBuf, PathBuf)> {
    if let Some(dir) = std::env::var_os("AUDIFY_DATA_DIR") {
        // Also turns forward slashes around, which some Windows functions insist on.
        let dir = std::path::absolute(dir)?;
        let music = dir.join("Music");
        return Ok((dir, music));
    }
    let data = app.path().app_data_dir()?;
    let music = app.path().audio_dir().map(|d| d.join("Audify")).unwrap_or(data.join("Music"));
    Ok((data, music))
}

fn setup(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let (data, music) = data_dir(app)?;
    std::fs::create_dir_all(&data)?;
    let db = Arc::new(Db::open(&data.join("library.db"))?);
    let settings =
        Arc::new(SettingsStore::load(db.clone(), music.to_string_lossy().into_owned())?);
    let artwork = ArtworkStore::new(data.join("artwork"))?;
    app.asset_protocol_scope().allow_directory(artwork.dir(), false)?;
    let current = settings.get();
    let player = Player::new(db.clone(), &current);

    let accounts = Arc::new(Accounts::new(db.clone()));
    let imports = {
        let (tasks, notices) = (app.clone(), app.clone());
        Imports::new(
            db.clone(),
            artwork.clone(),
            settings.clone(),
            accounts.clone(),
            move |task| tasks.state::<App>().jobs.add(Job::Task(task)),
            move |notice| match notice {
                ImportNotice::Import(update) => {
                    let _ = notices.emit("import", update);
                }
                ImportNotice::Songs => {
                    library_changed(&notices, LibraryChange::TRACKS);
                    notices.state::<App>().player.refresh();
                }
                ImportNotice::Playlists => library_changed(&notices, LibraryChange::PLAYLISTS),
                ImportNotice::Found(count) => {
                    library_changed(&notices, LibraryChange::PLAYLISTS);
                    let _ = notices.emit("songs-found", count);
                }
            },
        )?
    };

    app.manage(App {
        imports,
        accounts,
        jobs: Jobs::start(app.clone(), db.clone(), artwork.clone(), settings.clone()),
        db,
        settings,
        artwork,
        player: player.clone(),
        waveform_lock: Mutex::new(()),
    });

    tray::create(app)?;
    tray::sync(app, &current);
    shortcuts::register(app, &current);
    windows::sync_autostart(app, &current);
    let controls = media_controls::start(app);

    let handle = app.clone();
    player.set_listener(move |notice| match notice {
        Notice::State(state) => {
            if let Some(controls) = &controls {
                controls.update(&state);
            }
            tray::update(&handle, &state);
            let _ = handle.emit("player", *state);
        }
        Notice::SongStarted(track) => notifications::song_started(&handle, &track),
        Notice::Played(_) => library_changed(&handle, LibraryChange::HISTORY),
        Notice::Missing(_) => library_changed(&handle, LibraryChange::TRACKS),
        Notice::Problem(message) => problem(&handle, message),
    });

    if current.auto_scan != AutoScan::Off {
        app.state::<App>().jobs.rescan_if_useful();
    }
    if current.resume_on_launch {
        player.play();
    }
    Ok(())
}

pub fn run() {
    let app = tauri::Builder::default()
        // Must come first, so a second start hands over before doing anything.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| windows::show_main(app)))
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .level_for("symphonia_core", log::LevelFilter::Warn)
                .level_for("symphonia_bundle_mp3", log::LevelFilter::Error)
                .level_for("symphonia_metadata", log::LevelFilter::Error)
                .level_for("lofty", log::LevelFilter::Error)
                .max_file_size(1_000_000)
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![windows::AUTOSTART_FLAG]),
        ))
        .plugin(shortcuts::plugin())
        .setup(|app| setup(app.handle()))
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => windows::on_close(window, api),
            WindowEvent::Resized(_) => windows::on_resize(window),
            _ => {}
        })
        .invoke_handler(commands::handler())
        .build(tauri::generate_context!())
        .expect("Audify could not start");

    app.run(|app, event| {
        if let RunEvent::Exit = event {
            if let Some(state) = app.try_state::<App>() {
                state.jobs.cancel();
                state.imports.cancel_all();
                state.accounts.cancel_connecting();
                state.player.save();
            }
        }
    });
}
