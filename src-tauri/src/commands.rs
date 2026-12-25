//! The functions the interface can call. They stay thin: check the input, call
//! the right module, announce what changed.
//!
//! All of them are marked `async` so they run off the main thread and can
//! never freeze the window.

use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{Map, Value};
use tauri::ipc::Invoke;
use tauri::{AppHandle, Emitter, Manager, State, Wry};
use tauri_plugin_opener::OpenerExt;

use crate::audio::equaliser::BANDS;
use crate::audio::waveform;
use crate::error::{Error, Result};
use crate::imports::lists::{self, SongList};
use crate::imports::places::{self, Place};
use crate::imports::players::{self, Player, PlayerList};
use crate::imports::store::{self as import_store, Batch, Item, OnlineArtist, OnlineSong, Options};
use crate::integrations::apps::{self, Copied};
use crate::integrations::{discord, shortcuts, tray, windows};
use crate::library::edit::{self, TrackEdit};
use crate::library::import::{self, Job, MusicFolder, Progress};
use crate::library::queries::{self, LibraryStats, SearchResults};
use crate::library::recap::{self as recaps, Recap};
use crate::library::store as library_store;
use crate::library::{credits, Album, Artist, Genre, Sort, Track, TrackIds, TrackSource};
use crate::online::accounts::AccountView;
use crate::online::{links, RemoteList, Service};
use crate::player::queue::Repeat;
use crate::player::{PlayerState, QueueView, Report};
use crate::playlists::{self, ItemKind, Organisation};
use crate::profiles::{self, Profile};
use crate::settings::Settings;
use crate::{data_dir, library_changed, App, LibraryChange, ERASE_MARK};

type AppState<'a> = State<'a, App>;

pub fn handler() -> impl Fn(Invoke<Wry>) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        app_ready, app_info, reveal_in_explorer, open_library_folder, open_mini, close_mini, toggle_mini, allow_preview,
        get_settings, update_settings, reset_settings, preview_equaliser, discord_status, data_folder, delete_data,
        profiles_saved, profile_save, profile_export, profile_read, profile_use, profile_delete,
        library_stats, recap, recap_years, track_ids, get_tracks, get_albums, recent_albums, get_album, artist_albums,
        get_artists, get_artist, split_artist, get_genres, search, get_waveform,
        import_paths, rescan, cancel_import, import_progress, music_folders, add_music_folder,
        remove_music_folder,
        import_batches, import_items, import_read_files, import_read_links, import_read_list,
        import_start, import_retry, import_cancel, import_remove, import_set_match,
        import_accept_matches, scan_places, media_apps, copied_links, copied_list, spotify_export,
        import_songs, player_places, player_lists, import_player_lists,
        accounts, account_configure, account_connect, account_cancel, account_disconnect,
        account_lists,
        online_songs, online_artists, link_online_song, remove_online_songs, remove_online_artist,
        online_list, online_report,
        edit_tracks, set_album_artwork, set_liked, remove_tracks, locate_track,
        organisation, create_playlist, update_playlist, set_playlist_artwork, delete_playlist,
        add_to_playlist, already_in_playlist, remove_from_playlist, move_in_playlist,
        set_playlist_order, create_folder, rename_folder, set_folder_expanded, delete_folder,
        move_item,
        player_state, get_queue, play_tracks, play, pause, toggle_play, next, previous, seek,
        set_volume, change_volume, toggle_mute, set_shuffle, set_repeat, enqueue, queue_jump,
        queue_remove, queue_move, queue_clear, output_devices,
    ]
}

// ---- Application ----------------------------------------------------------

#[tauri::command(async)]
fn app_ready(app: AppHandle) {
    windows::reveal(&app);
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AppInfo {
    version: String,
    /// "owner/name" on GitHub. A fork that builds with GitHub Actions gets its own.
    repository: &'static str,
    artwork_dir: String,
}

#[tauri::command(async)]
fn app_info(app: AppHandle, state: AppState) -> AppInfo {
    AppInfo {
        version: app.package_info().version.to_string(),
        repository: option_env!("GITHUB_REPOSITORY")
            .filter(|r| !r.is_empty())
            .unwrap_or("TSteads/audify"),
        artwork_dir: state.artwork.dir().to_string_lossy().into_owned(),
    }
}

#[tauri::command(async)]
fn reveal_in_explorer(app: AppHandle, path: PathBuf) -> Result<()> {
    if !path.exists() {
        return Err(Error::msg("That file or folder no longer exists"));
    }
    app.opener().reveal_item_in_dir(path).map_err(|e| Error::msg(e.to_string()))
}

/// Where Audify keeps imported and downloaded files.
#[tauri::command(async)]
fn open_library_folder(app: AppHandle, state: AppState) -> Result<()> {
    let folder = state.settings.get().library_path;
    // Nothing may have been copied there yet.
    std::fs::create_dir_all(&folder)?;
    app.opener().open_path(folder, None::<&str>).map_err(|e| Error::msg(e.to_string()))
}

#[tauri::command(async)]
fn open_mini(app: AppHandle) -> Result<()> {
    windows::open_mini(&app)
}

#[tauri::command(async)]
fn close_mini(app: AppHandle) -> Result<()> {
    windows::close_mini(&app)
}

#[tauri::command(async)]
fn toggle_mini(app: AppHandle) -> Result<()> {
    windows::toggle_mini(&app)
}

/// Lets the interface show a picture the user just picked.
#[tauri::command(async)]
fn allow_preview(app: AppHandle, path: PathBuf) -> Result<()> {
    let is_image = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| ["jpg", "jpeg", "png", "webp", "gif", "bmp"].contains(&e.to_ascii_lowercase().as_str()));
    if !is_image {
        return Err(Error::msg("Please choose a JPG, PNG, WebP, GIF or BMP image"));
    }
    app.asset_protocol_scope().allow_file(path)?;
    Ok(())
}

// ---- Privacy --------------------------------------------------------------

/// Where the library, covers and settings are.
#[tauri::command(async)]
fn data_folder(app: AppHandle) -> Result<PathBuf> {
    Ok(data_dir(&app)?.0)
}

/// Deletes everything Audify stores, and starts again from the beginning. Music
/// files stay; only copies Audify made can go to the Recycle Bin along with it.
#[tauri::command(async)]
fn delete_data(app: AppHandle, state: AppState, copies: bool) -> Result<()> {
    state.imports.cancel_all();
    state.jobs.cancel();
    state.player.pause();
    if copies {
        let ids: Vec<i64> = {
            let conn = state.db.lock();
            let mut stmt = conn.prepare("SELECT id FROM tracks WHERE managed = 1")?;
            let rows = stmt.query_map([], |r| r.get(0))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let problems = edit::remove_tracks(&state.db, &state.artwork, &ids, true)?;
        if let Some(first) = problems.first() {
            library_changed(&app, LibraryChange::TRACKS);
            return Err(Error::msg(format!(
                "{} could not be moved to the Recycle Bin, so your other data was kept. {first}",
                if problems.len() == 1 { "A copy".into() } else { format!("{} copies", problems.len()) }
            )));
        }
    }
    for account in state.accounts.views()?.iter().filter(|a| a.connected) {
        // Without internet the service is not told, but the keys are deleted anyway.
        let _ = state.accounts.disconnect(account.service);
    }
    let mut settings = state.settings.get();
    if settings.autostart {
        settings.autostart = false;
        windows::sync_autostart(&app, &settings);
    }
    std::fs::write(data_dir(&app)?.0.join(ERASE_MARK), "")?;
    for window in app.webview_windows().values() {
        if let Err(error) = window.clear_all_browsing_data() {
            log::warn!("the display cache could not be cleared: {error}");
        }
    }
    app.restart()
}

// ---- Profiles -------------------------------------------------------------

#[tauri::command(async)]
fn profiles_saved(app: AppHandle) -> Result<Vec<Profile>> {
    Ok(profiles::list(&data_dir(&app)?.0))
}

#[tauri::command(async)]
fn profile_save(app: AppHandle, state: AppState, name: String) -> Result<Profile> {
    state.player.save();
    profiles::save_here(&data_dir(&app)?.0, &state.artwork, &name, false)
}

#[tauri::command(async)]
fn profile_export(app: AppHandle, state: AppState, path: PathBuf) -> Result<Profile> {
    state.player.save();
    let path = if path.extension().is_some_and(|e| e == profiles::EXTENSION) {
        path
    } else {
        PathBuf::from(format!("{}.{}", path.display(), profiles::EXTENSION))
    };
    let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    profiles::save(&data_dir(&app)?.0, &state.artwork, &path, &name, false)
}

#[tauri::command(async)]
fn profile_read(path: PathBuf) -> Result<Profile> {
    profiles::read(&path)
}

/// Saves how things are now, then switches to a profile. Audify restarts for
/// that, unless only the settings are wanted.
#[tauri::command(async)]
fn profile_use(
    app: AppHandle,
    state: AppState,
    path: PathBuf,
    only_settings: bool,
) -> Result<Settings> {
    let data = data_dir(&app)?.0;
    let name = profiles::read(&path)?.name;
    let current = state.settings.get();
    if !only_settings {
        state.imports.cancel_all();
        state.jobs.cancel();
        state.player.pause();
    }
    state.player.save();
    // The profile is read first, as saving can push out an old automatic one.
    let settings = profiles::settings_of(&path, &current)?;
    if !only_settings {
        profiles::stage(&data, &state.artwork, &path, &current)?;
    }
    let before = profiles::save_here(&data, &state.artwork, &format!("Before “{name}”"), true);
    if let Err(error) = before {
        profiles::unstage(&data);
        return Err(error);
    }
    if only_settings {
        return apply_all(app, state, settings);
    }
    app.restart()
}

#[tauri::command(async)]
fn profile_delete(app: AppHandle, path: PathBuf) -> Result<()> {
    profiles::delete(&data_dir(&app)?.0, &path)
}

// ---- Settings -------------------------------------------------------------

#[tauri::command(async)]
fn get_settings(state: AppState) -> Settings {
    state.settings.get()
}

#[tauri::command(async)]
fn update_settings(app: AppHandle, state: AppState, patch: Map<String, Value>) -> Result<Settings> {
    let (previous, updated) = state.settings.update(patch)?;
    state.player.apply_settings(&updated);
    state.discord.apply(&updated);
    tray::sync(&app, &updated);
    if previous.shortcuts != updated.shortcuts {
        shortcuts::register(&app, &updated);
    }
    if previous.autostart != updated.autostart {
        windows::sync_autostart(&app, &updated);
    }
    app.emit("settings", &updated)?;
    Ok(updated)
}

/// Lets the user hear the equaliser while a slider moves, without saving it.
#[tauri::command(async)]
fn preview_equaliser(state: AppState, bands: [f64; BANDS]) {
    state.player.set_equaliser(&bands);
}

/// Whether the song shows in the user's Discord profile.
#[tauri::command(async)]
fn discord_status(state: AppState) -> discord::View {
    state.discord.view()
}

/// Restores the defaults, keeping the library location.
#[tauri::command(async)]
fn reset_settings(app: AppHandle, state: AppState) -> Result<Settings> {
    let current = state.settings.get();
    let defaults =
        Settings { library_path: current.library_path, wrapped_seen: current.wrapped_seen, ..Settings::default() };
    apply_all(app, state, defaults)
}

fn apply_all(app: AppHandle, state: AppState, settings: Settings) -> Result<Settings> {
    let patch = match serde_json::to_value(settings)? {
        Value::Object(map) => map,
        _ => Map::new(),
    };
    update_settings(app, state, patch)
}

// ---- Library --------------------------------------------------------------

#[tauri::command(async)]
fn library_stats(state: AppState) -> Result<LibraryStats> {
    queries::stats(&state.db.lock())
}

/// The look back on a year. Works for any year, also while it still goes on.
#[tauri::command(async)]
fn recap(state: AppState, year: i32) -> Result<Recap> {
    recaps::recap(&state.db.lock(), year)
}

#[tauri::command(async)]
fn recap_years(state: AppState) -> Result<Vec<i32>> {
    recaps::years(&state.db.lock())
}

#[tauri::command(async)]
fn track_ids(
    state: AppState,
    source: TrackSource,
    sort: Option<Sort>,
    filter: Option<String>,
    service: Option<String>,
) -> Result<TrackIds> {
    queries::track_ids(
        &state.db.lock(),
        &source,
        sort.as_ref(),
        filter.as_deref(),
        service.as_deref(),
    )
}

#[tauri::command(async)]
fn get_tracks(state: AppState, ids: Vec<i64>) -> Result<Vec<Track>> {
    queries::tracks(&state.db.lock(), &ids)
}

#[tauri::command(async)]
fn get_albums(state: AppState, service: Option<String>) -> Result<Vec<Album>> {
    queries::albums(&state.db.lock(), service.as_deref())
}

#[tauri::command(async)]
fn recent_albums(state: AppState, limit: i64) -> Result<Vec<Album>> {
    queries::recent_albums(&state.db.lock(), limit)
}

#[tauri::command(async)]
fn get_album(state: AppState, id: i64) -> Result<Option<Album>> {
    queries::album(&state.db.lock(), id)
}

#[tauri::command(async)]
fn artist_albums(state: AppState, id: i64) -> Result<Vec<Album>> {
    queries::artist_albums(&state.db.lock(), id)
}

#[tauri::command(async)]
fn get_artists(state: AppState, service: Option<String>) -> Result<Vec<Artist>> {
    queries::artists(&state.db.lock(), service.as_deref())
}

#[tauri::command(async)]
fn get_artist(state: AppState, id: i64) -> Result<Option<Artist>> {
    queries::artist(&state.db.lock(), id)
}

/// Says whether a name stands for several artists. Returns whose page to show.
#[tauri::command(async)]
fn split_artist(app: AppHandle, state: AppState, id: i64, split: bool) -> Result<Option<i64>> {
    let shown = credits::set_split(&state.db.lock(), id, split)?;
    library_changed(&app, LibraryChange::TRACKS);
    Ok(shown)
}

#[tauri::command(async)]
fn get_genres(state: AppState, service: Option<String>) -> Result<Vec<Genre>> {
    queries::genres(&state.db.lock(), service.as_deref())
}

#[tauri::command(async)]
fn search(state: AppState, query: String, sort: Option<Sort>) -> Result<SearchResults> {
    queries::search(&state.db.lock(), &query, sort.as_ref())
}

#[tauri::command(async)]
fn get_waveform(state: AppState, id: i64) -> Result<Vec<u8>> {
    let cached = |state: &AppState| {
        state
            .db
            .lock()
            .query_row("SELECT peaks FROM waveforms WHERE track_id = ?", [id], |r| r.get::<_, Vec<u8>>(0))
            .ok()
    };
    if let Some(peaks) = cached(&state) {
        return Ok(peaks);
    }
    let _one_at_a_time = state.waveform_lock.lock();
    // While waiting, the user may have skipped on, or another request finished it.
    if let Some(peaks) = cached(&state) {
        return Ok(peaks);
    }
    if state.player.current_track() != Some(id) {
        return Err(Error::msg("No longer needed"));
    }
    let peaks =
        waveform::compute(&state.player.path_of(id)?).map_err(|e| Error::msg(e.to_string()))?;
    state.db.lock().execute(
        "INSERT OR REPLACE INTO waveforms (track_id, peaks) VALUES (?, ?)",
        rusqlite::params![id, peaks],
    )?;
    Ok(peaks)
}

// ---- Importing ------------------------------------------------------------

#[tauri::command(async)]
fn import_paths(
    state: AppState,
    paths: Vec<PathBuf>,
    copy: bool,
    playlist: Option<i64>,
    watch: bool,
) {
    state.jobs.add(Job::Import { paths, copy, playlist, watch });
}

#[tauri::command(async)]
fn rescan(state: AppState) {
    state.jobs.add(Job::Rescan { requested: true });
}

#[tauri::command(async)]
fn cancel_import(state: AppState) {
    state.jobs.cancel();
}

#[tauri::command(async)]
fn import_progress(state: AppState) -> Option<Progress> {
    state.jobs.progress()
}

#[tauri::command(async)]
fn music_folders(state: AppState) -> Result<Vec<MusicFolder>> {
    import::music_folders(&state.db.lock())
}

#[tauri::command(async)]
fn add_music_folder(state: AppState, path: PathBuf) -> Result<()> {
    if !path.is_dir() {
        return Err(Error::msg("That folder could not be found"));
    }
    state.jobs.add(Job::Import { paths: vec![path], copy: false, playlist: None, watch: true });
    Ok(())
}

/// Stops watching a folder. Its songs can stay or leave the library; the files
/// themselves are never touched.
#[tauri::command(async)]
fn remove_music_folder(app: AppHandle, state: AppState, id: i64, remove_songs: bool) -> Result<()> {
    let (path, ids) = {
        let conn = state.db.lock();
        let path: String =
            conn.query_row("SELECT path FROM music_folders WHERE id = ?", [id], |r| r.get(0))?;
        let mut stmt = conn.prepare("SELECT id, path FROM tracks WHERE managed = 0")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
        let prefix = format!("{}\\", path.trim_end_matches('\\')).to_lowercase();
        let ids: Vec<i64> = rows
            .filter_map(|r| r.ok())
            .filter(|(_, p)| p.to_lowercase().starts_with(&prefix))
            .map(|(id, _)| id)
            .collect();
        (path, ids)
    };
    state.db.lock().execute("DELETE FROM music_folders WHERE id = ?", [id])?;
    log::info!("stopped watching a music folder ({} characters)", path.len());
    if remove_songs {
        edit::remove_tracks(&state.db, &state.artwork, &ids, false)?;
        state.player.forget_tracks(&ids);
    }
    library_changed(&app, LibraryChange::TRACKS);
    Ok(())
}

// ---- Imports with a review ------------------------------------------------

#[tauri::command(async)]
fn import_batches(state: AppState) -> Result<Vec<Batch>> {
    import_store::batches(&state.db.lock())
}

#[tauri::command(async)]
fn import_items(state: AppState, batch: i64) -> Result<Vec<Item>> {
    import_store::items(&state.db.lock(), batch)
}

#[tauri::command(async)]
fn import_read_files(
    state: AppState,
    source: String,
    paths: Vec<PathBuf>,
    shortest: Option<f64>,
    playlist: Option<i64>,
) -> Result<i64> {
    if !["files", "folder", "scan"].contains(&source.as_str()) {
        return Err(Error::msg("Unknown import source"));
    }
    state.imports.read_files(&source, paths, shortest.unwrap_or(0.0), playlist)
}

#[tauri::command(async)]
fn import_read_links(state: AppState, text: String) -> Result<i64> {
    state.imports.read_links(&text)
}

/// The music apps on this PC that can be opened from the import page.
#[tauri::command(async)]
fn media_apps() -> Vec<&'static str> {
    ["spotify", "soundcloud"].into_iter().filter(|scheme| apps::opens(scheme)).collect()
}

#[tauri::command(async)]
fn copied_links(service: Option<String>) -> Vec<String> {
    apps::copied_links(service.as_deref())
}

/// The playlist or likes that were just copied from a service.
#[tauri::command(async)]
fn copied_list(service: Service) -> Copied {
    apps::copied_list(service.key())
}

/// Reads the copy of their data that Spotify sent the user.
#[tauri::command(async)]
fn spotify_export(paths: Vec<PathBuf>) -> Result<Vec<SongList>> {
    lists::from_spotify_export(&paths)
}

#[tauri::command(async)]
fn import_songs(state: AppState, list: SongList) -> Result<i64> {
    state.imports.read_songs(list)
}

/// Where the Music folder and the iTunes library are, if they exist.
#[tauri::command(async)]
fn player_places(app: AppHandle) -> (Option<String>, Option<String>) {
    let music = app.path().audio_dir().ok().filter(|p| p.is_dir());
    let itunes = music.as_deref().and_then(players::itunes_library);
    let show = |path: Option<PathBuf>| path.map(|p| p.to_string_lossy().into_owned());
    (show(music), show(itunes))
}

fn scan_player(
    app: &AppHandle,
    state: &App,
    player: Player,
    place: Option<&Path>,
) -> Result<Vec<PlayerList>> {
    let own = PathBuf::from(state.settings.get().library_path);
    players::scan(player, place, app.path().audio_dir().ok().as_deref(), &own)
}

#[tauri::command(async)]
fn player_lists(
    app: AppHandle,
    state: AppState,
    player: Player,
    place: Option<PathBuf>,
) -> Result<Vec<PlayerList>> {
    scan_player(&app, &state, player, place.as_deref())
}

/// Imports the lists with these ids. The player is read again, as the files
/// themselves were never sent to the interface.
#[tauri::command(async)]
fn import_player_lists(
    app: AppHandle,
    state: AppState,
    player: Player,
    place: Option<PathBuf>,
    ids: Vec<String>,
    copy: bool,
) -> Result<Vec<i64>> {
    let mut found = scan_player(&app, &state, player, place.as_deref())?;
    found.retain(|list| ids.contains(&list.id) && list.count > 0);
    state.imports.read_player(player, found, copy)
}

#[tauri::command(async)]
fn import_read_list(state: AppState, service: Service, list: ListChoice) -> Result<i64> {
    state.imports.read_list(service, list.into())
}

/// A list picked by the user, as `account_lists` returned it.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListChoice {
    kind: String,
    id: String,
    name: String,
    url: Option<String>,
    artwork_url: Option<String>,
}

impl From<ListChoice> for RemoteList {
    fn from(list: ListChoice) -> Self {
        // Only what can be part of an address, as it is put into one.
        let clean = |s: String| s.chars().filter(|c| c.is_ascii_alphanumeric() || ":-_".contains(*c)).collect();
        Self {
            kind: clean(list.kind),
            id: clean(list.id),
            name: list.name,
            owner: None,
            count: None,
            url: list.url,
            artwork_url: list.artwork_url,
        }
    }
}

#[tauri::command(async)]
fn import_start(state: AppState, batch: i64, items: Vec<i64>, options: Options) -> Result<()> {
    state.imports.start(batch, &items, options)
}

#[tauri::command(async)]
fn import_retry(state: AppState, batch: i64) -> Result<()> {
    state.imports.retry(batch)
}

#[tauri::command(async)]
fn import_cancel(state: AppState, batch: i64) {
    state.imports.cancel(batch);
}

#[tauri::command(async)]
fn import_remove(state: AppState, batch: i64) -> Result<()> {
    state.imports.remove(batch)
}

#[tauri::command(async)]
fn import_set_match(state: AppState, item: i64, track: Option<i64>) -> Result<Item> {
    state.imports.set_match(item, track)
}

#[tauri::command(async)]
fn import_accept_matches(state: AppState, batch: i64) -> Result<Vec<Item>> {
    state.imports.accept_matches(batch)
}

#[tauri::command(async)]
fn scan_places(app: AppHandle) -> Vec<Place> {
    places::suggestions(&app)
}

// ---- Accounts and online songs --------------------------------------------

#[tauri::command(async)]
fn accounts(state: AppState) -> Result<Vec<AccountView>> {
    state.accounts.views()
}

fn accounts_changed(app: &AppHandle) {
    if let Ok(views) = app.state::<App>().accounts.views() {
        let _ = app.emit("accounts", views);
    }
}

#[tauri::command(async)]
fn account_configure(
    app: AppHandle,
    state: AppState,
    service: Service,
    client_id: String,
    secret: Option<String>,
) -> Result<()> {
    state.accounts.configure(service, &client_id, secret.as_deref())?;
    accounts_changed(&app);
    Ok(())
}

/// Returns once the user has finished signing in, or has given up.
#[tauri::command(async)]
fn account_connect(app: AppHandle, state: AppState, service: Service) -> Result<()> {
    let result = state.accounts.connect(
        service,
        &|url| {
            app.opener()
                .open_url(url, None::<&str>)
                .map_err(|e| Error::msg(format!("The browser could not be opened: {e}")))
        },
        &|| accounts_changed(&app),
    );
    accounts_changed(&app);
    if result.is_ok() {
        windows::show_main(&app);
    }
    result
}

#[tauri::command(async)]
fn account_cancel(state: AppState) {
    state.accounts.cancel_connecting();
}

/// Signs out and deletes what came from the account, except for music files
/// and playlists. Returns whether the service itself was told.
#[tauri::command(async)]
fn account_disconnect(app: AppHandle, state: AppState, service: Service) -> Result<bool> {
    let revoked = state.accounts.disconnect(service)?;
    let gone = import_store::forget_service(&mut state.db.lock(), service.key())?;
    accounts_changed(&app);
    forget_entries(&app, &state, &gone)?;
    Ok(revoked)
}

#[tauri::command(async)]
fn account_lists(app: AppHandle, state: AppState, service: Service) -> Result<Vec<RemoteList>> {
    let lists = state.accounts.lists(service);
    if lists.is_err() {
        // An expired sign-in has been removed by now.
        accounts_changed(&app);
    }
    lists
}

#[tauri::command(async)]
fn online_songs(state: AppState) -> Result<Vec<OnlineSong>> {
    import_store::online_songs(&state.db.lock())
}

/// The playlist or likes behind a link, if the service's own player can show
/// them without an account.
#[tauri::command(async)]
fn online_list(state: AppState, link: String) -> Result<Option<links::OpenList>> {
    links::open_list(&state.accounts, &link)
}

#[tauri::command(async)]
fn online_report(state: AppState, token: u64, turn: u32, report: Report) {
    state.player.report(token, turn, report);
}

#[tauri::command(async)]
fn online_artists(state: AppState) -> Result<Vec<OnlineArtist>> {
    import_store::online_artists(&state.db.lock())
}

#[tauri::command(async)]
fn link_online_song(state: AppState, song: i64, track: i64) -> Result<()> {
    state.imports.link(song, track)
}

/// Cleans up after songs that a service played were deleted.
fn forget_entries(app: &AppHandle, state: &App, gone: &[i64]) -> Result<()> {
    state.player.forget_tracks(gone);
    let unused = library_store::prune(&state.db.lock())?;
    state.artwork.delete(&unused);
    library_changed(app, LibraryChange::TRACKS);
    Ok(())
}

#[tauri::command(async)]
fn remove_online_songs(app: AppHandle, state: AppState, ids: Vec<i64>) -> Result<()> {
    let gone = import_store::remove_online_songs(&mut state.db.lock(), &ids)?;
    forget_entries(&app, &state, &gone)
}

#[tauri::command(async)]
fn remove_online_artist(state: AppState, id: i64) -> Result<()> {
    import_store::remove_online_artist(&state.db.lock(), id)?;
    state.imports.playlists_changed();
    Ok(())
}

// ---- Editing --------------------------------------------------------------

#[tauri::command(async)]
fn edit_tracks(app: AppHandle, state: AppState, ids: Vec<i64>, edit: TrackEdit) -> Result<Vec<String>> {
    let problems =
        edit::edit_tracks(&state.db, &state.artwork, &state.settings.get(), &ids, &edit)?;
    library_changed(&app, LibraryChange::TRACKS);
    state.player.refresh();
    Ok(problems)
}

#[tauri::command(async)]
fn set_album_artwork(
    app: AppHandle,
    state: AppState,
    id: i64,
    path: Option<String>,
) -> Result<Vec<String>> {
    let problems =
        edit::set_album_artwork(&state.db, &state.artwork, &state.settings.get(), id, path)?;
    library_changed(&app, LibraryChange::TRACKS);
    state.player.refresh();
    Ok(problems)
}

#[tauri::command(async)]
fn set_liked(app: AppHandle, state: AppState, ids: Vec<i64>, liked: bool) -> Result<()> {
    edit::set_liked(&mut state.db.lock(), &ids, liked)?;
    library_changed(&app, LibraryChange::LIKED);
    if state.player.current_track().is_some_and(|id| ids.contains(&id)) {
        state.player.refresh();
    }
    Ok(())
}

pub fn toggle_like_current(app: &AppHandle) -> Result<()> {
    let state = app.state::<App>();
    let Some(track) = state.player.snapshot().track else { return Ok(()) };
    set_liked(app.clone(), state, vec![track.id], !track.liked)
}

#[tauri::command(async)]
fn remove_tracks(
    app: AppHandle,
    state: AppState,
    ids: Vec<i64>,
    delete_copies: bool,
) -> Result<Vec<String>> {
    // Stop using the files before any of them goes to the Recycle Bin.
    state.player.forget_tracks(&ids);
    let problems = edit::remove_tracks(&state.db, &state.artwork, &ids, delete_copies)?;
    library_changed(&app, LibraryChange::TRACKS);
    Ok(problems)
}

#[tauri::command(async)]
fn locate_track(app: AppHandle, state: AppState, id: i64, path: PathBuf) -> Result<()> {
    edit::locate(&state.db, id, &path)?;
    library_changed(&app, LibraryChange::TRACKS);
    Ok(())
}

// ---- Playlists and folders -------------------------------------------------

#[tauri::command(async)]
fn organisation(state: AppState) -> Result<Organisation> {
    playlists::organisation(&state.db.lock())
}

#[tauri::command(async)]
fn create_playlist(
    app: AppHandle,
    state: AppState,
    name: String,
    folder: Option<i64>,
    tracks: Vec<i64>,
) -> Result<i64> {
    let id = {
        let mut conn = state.db.lock();
        let id = playlists::create_playlist(&conn, &name, folder)?;
        if !tracks.is_empty() {
            playlists::add_tracks(&mut conn, id, &tracks)?;
        }
        id
    };
    library_changed(&app, LibraryChange::PLAYLISTS);
    Ok(id)
}

#[tauri::command(async)]
fn update_playlist(
    app: AppHandle,
    state: AppState,
    id: i64,
    name: Option<String>,
    description: Option<String>,
) -> Result<()> {
    playlists::update_playlist(&state.db.lock(), id, name.as_deref(), description.as_deref())?;
    library_changed(&app, LibraryChange::PLAYLISTS);
    Ok(())
}

#[tauri::command(async)]
fn set_playlist_artwork(
    app: AppHandle,
    state: AppState,
    id: i64,
    path: Option<String>,
) -> Result<()> {
    let artwork = match path {
        Some(path) => Some(state.artwork.store_file(
            &state.db,
            Path::new(&path),
            state.settings.get().artwork_size,
        )?),
        None => None,
    };
    playlists::set_playlist_artwork(&state.db.lock(), id, artwork.as_deref())?;
    library_changed(&app, LibraryChange::PLAYLISTS);
    Ok(())
}

#[tauri::command(async)]
fn delete_playlist(app: AppHandle, state: AppState, id: i64) -> Result<()> {
    playlists::delete_playlist(&state.db.lock(), id)?;
    library_changed(&app, LibraryChange::PLAYLISTS);
    Ok(())
}

#[tauri::command(async)]
fn add_to_playlist(app: AppHandle, state: AppState, id: i64, tracks: Vec<i64>) -> Result<()> {
    playlists::add_tracks(&mut state.db.lock(), id, &tracks)?;
    library_changed(&app, LibraryChange::PLAYLISTS);
    Ok(())
}

#[tauri::command(async)]
fn already_in_playlist(state: AppState, id: i64, tracks: Vec<i64>) -> Result<Vec<i64>> {
    playlists::already_in(&state.db.lock(), id, &tracks)
}

#[tauri::command(async)]
fn remove_from_playlist(app: AppHandle, state: AppState, id: i64, entries: Vec<i64>) -> Result<()> {
    playlists::remove_entries(&mut state.db.lock(), id, &entries)?;
    library_changed(&app, LibraryChange::PLAYLISTS);
    Ok(())
}

#[tauri::command(async)]
fn move_in_playlist(
    app: AppHandle,
    state: AppState,
    id: i64,
    entries: Vec<i64>,
    before: Option<i64>,
) -> Result<()> {
    playlists::move_entries(&mut state.db.lock(), id, &entries, before)?;
    library_changed(&app, LibraryChange::PLAYLISTS);
    Ok(())
}

#[tauri::command(async)]
fn set_playlist_order(app: AppHandle, state: AppState, id: i64, entries: Vec<i64>) -> Result<()> {
    playlists::set_entry_order(&mut state.db.lock(), id, &entries)?;
    library_changed(&app, LibraryChange::PLAYLISTS);
    Ok(())
}

#[tauri::command(async)]
fn create_folder(
    app: AppHandle,
    state: AppState,
    name: String,
    parent: Option<i64>,
) -> Result<i64> {
    let id = playlists::create_folder(&state.db.lock(), &name, parent)?;
    library_changed(&app, LibraryChange::PLAYLISTS);
    Ok(id)
}

#[tauri::command(async)]
fn rename_folder(app: AppHandle, state: AppState, id: i64, name: String) -> Result<()> {
    playlists::rename_folder(&state.db.lock(), id, &name)?;
    library_changed(&app, LibraryChange::PLAYLISTS);
    Ok(())
}

#[tauri::command(async)]
fn set_folder_expanded(app: AppHandle, state: AppState, id: i64, expanded: bool) -> Result<()> {
    playlists::set_folder_expanded(&state.db.lock(), id, expanded)?;
    library_changed(&app, LibraryChange::PLAYLISTS);
    Ok(())
}

#[tauri::command(async)]
fn delete_folder(app: AppHandle, state: AppState, id: i64, delete_contents: bool) -> Result<()> {
    playlists::delete_folder(&mut state.db.lock(), id, delete_contents)?;
    library_changed(&app, LibraryChange::PLAYLISTS);
    Ok(())
}

#[tauri::command(async)]
fn move_item(
    app: AppHandle,
    state: AppState,
    kind: ItemKind,
    id: i64,
    parent: Option<i64>,
    before: Option<(ItemKind, i64)>,
) -> Result<()> {
    playlists::move_item(&mut state.db.lock(), kind, id, parent, before)?;
    library_changed(&app, LibraryChange::PLAYLISTS);
    Ok(())
}

// ---- Playback --------------------------------------------------------------

#[tauri::command(async)]
fn player_state(state: AppState) -> PlayerState {
    state.player.snapshot()
}

#[tauri::command(async)]
fn get_queue(state: AppState) -> QueueView {
    state.player.queue_view()
}

#[tauri::command(async)]
fn play_tracks(
    state: AppState,
    ids: Vec<i64>,
    start: Option<usize>,
    shuffle: Option<bool>,
    context: Option<Value>,
) {
    state.player.play_tracks(&ids, start, shuffle, context);
}

#[tauri::command(async)]
fn play(state: AppState) {
    state.player.play();
}

#[tauri::command(async)]
fn pause(state: AppState) {
    state.player.pause();
}

#[tauri::command(async)]
fn toggle_play(state: AppState) {
    state.player.toggle();
}

#[tauri::command(async)]
fn next(state: AppState) {
    state.player.next();
}

#[tauri::command(async)]
fn previous(state: AppState) {
    state.player.previous();
}

#[tauri::command(async)]
fn seek(state: AppState, seconds: f64) {
    state.player.seek(seconds);
}

#[tauri::command(async)]
fn set_volume(state: AppState, volume: f64) {
    state.player.set_volume(volume);
}

#[tauri::command(async)]
fn change_volume(state: AppState, delta: f64) {
    state.player.change_volume(delta);
}

#[tauri::command(async)]
fn toggle_mute(state: AppState) {
    state.player.toggle_mute();
}

#[tauri::command(async)]
fn set_shuffle(state: AppState, shuffle: bool) {
    state.player.set_shuffle(shuffle);
}

#[tauri::command(async)]
fn set_repeat(state: AppState, repeat: Repeat) {
    state.player.set_repeat(repeat);
}

#[tauri::command(async)]
fn enqueue(state: AppState, ids: Vec<i64>, first: bool) {
    state.player.enqueue(&ids, first);
}

#[tauri::command(async)]
fn queue_jump(state: AppState, uid: u64) {
    state.player.queue_jump(uid);
}

#[tauri::command(async)]
fn queue_remove(state: AppState, uids: Vec<u64>) {
    state.player.queue_remove(&uids);
}

#[tauri::command(async)]
fn queue_move(state: AppState, uid: u64, before: Option<u64>) {
    state.player.queue_move(uid, before);
}

#[tauri::command(async)]
fn queue_clear(state: AppState) {
    state.player.queue_clear();
}

#[tauri::command(async)]
fn output_devices() -> Vec<crate::audio::engine::DeviceInfo> {
    crate::audio::engine::output_devices()
}
