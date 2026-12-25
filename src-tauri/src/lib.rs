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
mod profiles;
mod settings;

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, RunEvent, WindowEvent};
use tauri_plugin_log::{Target, TargetKind};

use db::Db;
use imports::{Imports, Notice as ImportNotice};
use integrations::discord::Discord;
use integrations::loudness::Loudness;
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
    pub loudness: Loudness,
    pub discord: Discord,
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

/// Left in the data folder when the user wants everything deleted. The files
/// are in use while Audify runs, so the next start does it.
pub const ERASE_MARK: &str = "delete-everything";

fn erase_if_asked(data: &Path, logs: Option<PathBuf>) {
    let mark = data.join(ERASE_MARK);
    if !mark.exists() {
        return;
    }
    let files = ["library.db", "library.db-wal", "library.db-shm"].map(|name| data.join(name));
    // The previous Audify may still be closing its files.
    for _ in 0..50 {
        for file in files.iter().filter(|f| f.exists()) {
            let _ = std::fs::remove_file(file);
        }
        if files.iter().all(|f| !f.exists()) {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    profiles::erase(data);
    let artwork = data.join("artwork");
    let _ = std::fs::remove_dir_all(&artwork);
    if artwork.exists() || files.iter().any(|f| f.exists()) {
        log::error!("not everything could be deleted; the next start tries again");
        return;
    }
    for log in logs.and_then(|dir| std::fs::read_dir(dir).ok()).into_iter().flatten().flatten() {
        let _ = std::fs::OpenOptions::new().write(true).truncate(true).open(log.path());
    }
    let _ = std::fs::remove_file(mark);
}

/// `AUDIFY_DATA_DIR` moves everything, for portable use and for testing.
pub fn moved_dir() -> Option<PathBuf> {
    // Also turns forward slashes around, which some Windows functions insist on.
    std::path::absolute(std::env::var_os("AUDIFY_DATA_DIR")?).ok()
}

fn log_dir(app: &AppHandle) -> Option<PathBuf> {
    moved_dir().map(|dir| dir.join("logs")).or_else(|| app.path().app_log_dir().ok())
}

/// The folders for the library data and for copied music.
pub fn data_dir(app: &AppHandle) -> tauri::Result<(PathBuf, PathBuf)> {
    if let Some(dir) = moved_dir() {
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
    erase_if_asked(&data, log_dir(app));
    let imported = profiles::take_over(&data);
    let db = Arc::new(Db::open(&data.join("library.db"))?);
    let settings =
        Arc::new(SettingsStore::load(db.clone(), music.to_string_lossy().into_owned())?);
    let artwork = ArtworkStore::new(data.join("artwork"))?;
    if imported {
        if let Err(error) = profiles::tidy_covers(&db, &artwork) {
            log::warn!("old covers could not be deleted: {error}");
        }
    }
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
                ImportNotice::Replaced(entries) => {
                    notices.state::<App>().player.substitute(&entries);
                    library_changed(&notices, LibraryChange::TRACKS);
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
        loudness: Loudness::start(),
        discord: Discord::start(app.clone(), &current),
        waveform_lock: Mutex::new(()),
    });

    windows::create_main(app, &data.join("player"))?;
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
            let app = handle.state::<App>();
            app.loudness.update(&state);
            app.discord.update(&state);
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
    let log_target = match moved_dir() {
        Some(dir) => {
            std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", dir.join("webview"));
            TargetKind::Folder { path: dir.join("logs"), file_name: None }
        }
        None => TargetKind::LogDir { file_name: None },
    };
    let mut context = tauri::generate_context!();
    if let Some(dir) = moved_dir() {
        // Runs beside the installed Audify, and only once for each folder.
        let mut hasher = DefaultHasher::new();
        dir.hash(&mut hasher);
        let identifier = &mut context.config_mut().identifier;
        *identifier = format!("{identifier}.{:x}", hasher.finish());
    }
    let app = tauri::Builder::default()
        // Must come first, so a second start hands over before doing anything.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| windows::show_main(app)))
        .plugin(
            tauri_plugin_log::Builder::new()
                .targets([Target::new(TargetKind::Stdout), Target::new(log_target)])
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
        .build(context)
        .expect("Audify could not start");

    app.run(|app, event| {
        let Some(state) = app.try_state::<App>() else { return };
        match event {
            // The browser is still there.
            RunEvent::ExitRequested { .. } => state.loudness.leave(),
            RunEvent::Exit => {
                state.jobs.cancel();
                state.imports.cancel_all();
                state.accounts.cancel_connecting();
                state.player.save();
            }
            _ => {}
        }
    });
}
