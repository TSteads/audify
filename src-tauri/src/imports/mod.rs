//! The import manager. Whatever the source, an import goes the same way:
//!
//! 1. *Reading*: files or online lists are looked at, nothing is changed yet.
//! 2. *Review*: the user sees what was found and picks. Lists that were ticked
//!    in an app or account skip this step.
//! 3. *Running*: files are added, downloads fetched, online songs matched.
//! 4. *Done*: the result stays in the history, and what failed can be retried.
//!
//! Files are handled on the thread that also rescans the library. Looking
//! things up online and downloading each have a thread of their own, so a slow
//! website never holds up anything else.

pub mod lists;
mod markup;
pub mod matching;
pub mod places;
pub mod players;
pub mod store;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde::Serialize;
use walkdir::WalkDir;

use crate::db::Db;
use crate::error::{Error, Result};
use crate::library::artwork::ArtworkStore;
use crate::library::import::{self, Context, Existing, Outcome, Summary};
use crate::library::is_audio_file;
use crate::online::accounts::Accounts;
use crate::online::{
    download, http, links, soundcloud, spotify, youtube, Access, Remote, RemoteList, Service,
};
use crate::settings::{DuplicateMode, SettingsStore};
use matching::{Level, Library};
use lists::SongList;
use players::PlayerList;
use store::{Batch, Destination, Item, NewBatch, Options};

/// How often the interface hears about a running import.
const PACE: Duration = Duration::from_millis(150);

/// Links without a title have to be looked up one by one.
const MOST_LOOKUPS: usize = 1000;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Update {
    pub batch: Batch,
    /// Only the items that changed.
    pub items: Vec<Item>,
    /// How far the current step is. Not known while a list is still loading.
    pub progress: Option<Steps>,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Steps {
    pub done: usize,
    pub total: usize,
}

// Handed over once and never stored.
#[allow(clippy::large_enum_variant)]
pub enum Notice {
    Import(Update),
    /// Songs were added to the library.
    Songs,
    /// Playlists or online songs changed.
    Playlists,
    /// Files took the place of songs that a service played: the entries that
    /// are gone, and what they became.
    Replaced(Vec<(i64, i64)>),
    /// This many saved online songs were found in the library.
    Found(usize),
}

type Task = Box<dyn FnOnce() + Send>;

fn worker(name: &str) -> Sender<Task> {
    let (tx, rx) = mpsc::channel::<Task>();
    std::thread::Builder::new()
        .name(name.into())
        .spawn(move || rx.into_iter().for_each(|task| task()))
        .expect("a worker thread could not be started");
    tx
}

pub struct Imports {
    db: Arc<Db>,
    artwork: ArtworkStore,
    settings: Arc<SettingsStore>,
    accounts: Arc<Accounts>,
    lookups: Sender<Task>,
    downloads: Sender<Task>,
    /// Runs a task on the library thread.
    files: Box<dyn Fn(Task) + Send + Sync>,
    notify: Box<dyn Fn(Notice) + Send + Sync>,
    cancels: Mutex<HashMap<i64, Arc<AtomicBool>>>,
}

/// Collects changes and passes them on at a steady rate.
struct Reporter<'a> {
    imports: &'a Imports,
    batch: i64,
    changed: Vec<Item>,
    last: Instant,
    steps: Option<Steps>,
}

impl Reporter<'_> {
    fn expect(&mut self, total: usize) {
        self.steps = Some(Steps { done: 0, total });
        self.flush();
    }
    fn step(&mut self, item: &Item) {
        if let Some(steps) = &mut self.steps {
            steps.done += 1;
        }
        self.change(item);
    }
    fn change(&mut self, item: &Item) {
        // While something downloads, only its latest state matters.
        if self.changed.last().is_some_and(|last| last.id == item.id) {
            self.changed.pop();
        }
        self.changed.push(item.clone());
        if self.last.elapsed() > PACE {
            self.flush();
        }
    }
    fn flush(&mut self) {
        self.last = Instant::now();
        self.imports.announce_steps(self.batch, std::mem::take(&mut self.changed), self.steps);
    }
}

impl Imports {
    pub fn new(
        db: Arc<Db>,
        artwork: ArtworkStore,
        settings: Arc<SettingsStore>,
        accounts: Arc<Accounts>,
        files: impl Fn(Task) + Send + Sync + 'static,
        notify: impl Fn(Notice) + Send + Sync + 'static,
    ) -> Result<Arc<Self>> {
        store::recover(&db.lock())?;
        Ok(Arc::new(Self {
            db,
            artwork,
            settings,
            accounts,
            lookups: worker("lookups"),
            downloads: worker("downloads"),
            files: Box::new(files),
            notify: Box::new(notify),
            cancels: Mutex::new(HashMap::new()),
        }))
    }

    fn context(&self) -> Context {
        Context {
            db: self.db.clone(),
            artwork: self.artwork.clone(),
            settings: self.settings.get(),
        }
    }

    fn announce(&self, batch: i64, items: Vec<Item>) {
        self.announce_steps(batch, items, None);
    }

    fn announce_steps(&self, batch: i64, items: Vec<Item>, progress: Option<Steps>) {
        // The user may have removed the import from the list.
        let batch = store::batch(&self.db.lock(), batch);
        if let Ok(batch) = batch {
            (self.notify)(Notice::Import(Update { batch, items, progress }));
        }
    }

    fn reporter(&self, batch: i64) -> Reporter<'_> {
        Reporter { imports: self, batch, changed: vec![], last: Instant::now(), steps: None }
    }

    fn cancel_flag(&self, batch: i64) -> Arc<AtomicBool> {
        let flag = Arc::new(AtomicBool::new(false));
        self.cancels.lock().insert(batch, flag.clone());
        flag
    }

    pub fn cancel(&self, batch: i64) {
        if let Some(flag) = self.cancels.lock().get(&batch) {
            flag.store(true, Ordering::Release);
        }
    }

    pub fn cancel_all(&self) {
        for flag in self.cancels.lock().values() {
            flag.store(true, Ordering::Release);
        }
    }

    /// Removes an import from the history. Imported music stays.
    pub fn remove(&self, batch: i64) -> Result<()> {
        self.cancel(batch);
        self.db.lock().execute("DELETE FROM import_batches WHERE id = ?", [batch])?;
        Ok(())
    }

    /// Runs the reading step and records how it ended.
    fn reading(self: &Arc<Self>, batch: i64, read: impl FnOnce(&Self, &AtomicBool) -> Result<()>) {
        let cancel = self.cancel_flag(batch);
        let result = if cancel.load(Ordering::Acquire) { Ok(()) } else { read(self, &cancel) };
        self.cancels.lock().remove(&batch);
        let error = match result {
            Err(error) => Some(error.to_string()),
            Ok(()) if cancel.load(Ordering::Acquire) => Some("Stopped before everything was read".into()),
            Ok(()) => None,
        };
        let complete = error.is_none();
        let saved = store::set_state(&self.db.lock(), batch, "review", error.as_deref());
        if let Err(error) = saved {
            log::error!("import {batch}: {error}");
        }
        if complete {
            match self.start_by_itself(batch) {
                Ok(true) => return,
                Ok(false) => {}
                Err(error) => log::error!("import {batch}: {error}"),
            }
        }
        self.announce(batch, vec![]);
    }

    /// Goes on without a review where the user has already chosen what to
    /// import. Returns whether something was started.
    fn start_by_itself(self: &Arc<Self>, batch: i64) -> Result<bool> {
        let (items, options) = {
            let conn = self.db.lock();
            let current = store::batch(&conn, batch)?;
            if !current.options.auto {
                return Ok(false);
            }
            let mut options = current.options;
            // The same list was imported before: bring its playlist up to date.
            if let (Destination::New { .. }, Some(id)) = (&options.playlist, current.earlier_playlist_id) {
                options.playlist = Destination::Existing { id };
            }
            let items: Vec<i64> = store::items(&conn, batch)?
                .iter()
                .filter(|i| i.status == "ready")
                .map(|i| i.id)
                .collect();
            if items.is_empty() {
                store::set_state(&conn, batch, "done", None)?;
                return Ok(false);
            }
            (items, options)
        };
        self.start(batch, &items, options)?;
        Ok(true)
    }

    // ---- Files -----------------------------------------------------------

    /// Looks through files and folders. `source` is "files", "folder" or "scan".
    pub fn read_files(
        self: &Arc<Self>,
        source: &str,
        paths: Vec<PathBuf>,
        shortest: f64,
        playlist: Option<i64>,
    ) -> Result<i64> {
        if paths.is_empty() {
            return Err(Error::msg("Please choose something to import"));
        }
        let scan = source == "scan";
        if scan {
            if let Some(path) = paths.iter().find(|p| places::is_private(p)) {
                return Err(Error::msg(format!(
                    "{} holds private data of Windows or other programs and is not searched",
                    import::display_path(path)
                )));
            }
        }
        let name = match paths.as_slice() {
            [one] => match import::file_name(one) {
                name if name.is_empty() => import::display_path(one),
                name => name,
            },
            many if source == "files" => format!("{} files", many.len()),
            many => format!("{} folders", many.len()),
        };
        let settings = self.settings.get();
        let options = Options {
            copy: settings.import_mode != crate::settings::ImportMode::Reference,
            skip_duplicates: settings.duplicates != DuplicateMode::Off,
            watch: source == "folder",
            roots: paths.iter().map(|p| import::display_path(p)).collect(),
            playlist: playlist.map_or(Destination::None, |id| Destination::Existing { id }),
            ..Default::default()
        };
        self.read_paths(source, &name, None, options, paths, shortest)
    }

    /// Imports what the user ticked in another player, each list by itself.
    pub fn read_player(
        self: &Arc<Self>,
        player: players::Player,
        lists: Vec<PlayerList>,
        copy: bool,
    ) -> Result<Vec<i64>> {
        if lists.is_empty() {
            return Err(Error::msg("Please pick at least one list"));
        }
        let mut batches = Vec::new();
        for list in lists {
            let origin = format!("{}:{}:{}", player.key(), list.kind, list.id);
            let options = Options {
                copy,
                like: list.kind == "liked",
                auto: true,
                playlist: match list.kind {
                    "playlist" | "liked" => Destination::New { name: list.name.clone() },
                    _ => Destination::None,
                },
                ..Default::default()
            };
            batches.push(self.read_paths("app", &list.name, Some(&origin), options, list.files, 0.0)?);
        }
        Ok(batches)
    }

    fn read_paths(
        self: &Arc<Self>,
        source: &str,
        name: &str,
        origin: Option<&str>,
        options: Options,
        paths: Vec<PathBuf>,
        shortest: f64,
    ) -> Result<i64> {
        let scan = source == "scan";
        let batch = store::create_batch(
            &self.db.lock(),
            &NewBatch {
                source,
                name,
                url: None,
                artwork_url: None,
                origin,
                state: "reading",
                options,
            },
        )?;
        self.announce(batch, vec![]);
        let this = self.clone();
        (self.files)(Box::new(move || {
            this.reading(batch, |imports, cancel| {
                imports.look_through(batch, &paths, scan, shortest, cancel)
            });
        }));
        Ok(batch)
    }

    fn look_through(
        &self,
        batch: i64,
        paths: &[PathBuf],
        scan: bool,
        shortest: f64,
        cancel: &AtomicBool,
    ) -> Result<()> {
        let mut files = Vec::new();
        let mut refused = Vec::new();
        for path in paths {
            if path.is_dir() && scan {
                files.extend(
                    WalkDir::new(path)
                        .sort_by_file_name()
                        .into_iter()
                        .filter_entry(|e| !cancel.load(Ordering::Relaxed) && places::may_enter(e))
                        .filter_map(Result::ok)
                        .filter(|e| e.file_type().is_file() && is_audio_file(e.path()))
                        .map(walkdir::DirEntry::into_path),
                );
            } else if path.is_dir() {
                import::collect(path, &mut files, cancel);
            } else if is_audio_file(path) {
                files.push(path.clone());
            } else {
                let protected = path.extension().is_some_and(|e| {
                    ["m4p", "wma", "aax", "aa"].iter().any(|p| e.eq_ignore_ascii_case(p))
                });
                refused.push((path, match (path.exists(), protected) {
                    (false, _) => "The file could not be found",
                    (_, true) => "This type is not supported. Copy-protected files cannot be imported.",
                    _ => "This file type is not supported",
                }));
            }
        }
        // Overlapping folders must not list a file twice.
        let mut seen = HashSet::new();
        files.retain(|f| seen.insert(import::display_path(f).to_lowercase()));

        let context = self.context();
        let mut reporter = self.reporter(batch);
        reporter.expect(refused.len() + files.len());
        let mut position = 0;
        for (path, reason) in refused {
            let mut item = file_item(batch, position, path);
            item.status = "failed".into();
            item.note = Some(reason.into());
            position += 1;
            store::add_item(&self.db.lock(), &mut item)?;
            reporter.step(&item);
        }
        let mode = match context.settings.duplicates {
            DuplicateMode::Off => DuplicateMode::Exact,
            mode => mode,
        };
        let mut fingerprints: HashMap<String, String> = HashMap::new();
        import::read_files(&context, &files, cancel, &mut |index, file| {
            let mut item = file_item(batch, position + index as i64, &file.source);
            match file.record {
                Ok(record) => {
                    if scan && record.meta.duration < shortest {
                        return Ok(());
                    }
                    let conn = self.db.lock();
                    match import::find_existing(&conn, &record, mode)? {
                        // The known file is gone, so importing this one repairs the song.
                        Some(Existing::SameContent { path, .. }) if !Path::new(&path).is_file() => {
                            item.note = Some("Replaces a missing file in your library".into());
                        }
                        Some(existing) => {
                            let (id, why) = existing.describe();
                            item.match_id = Some(id);
                            item.match_level = Some("exists".into());
                            item.note = Some(why);
                        }
                        None => {
                            if let Some(title) = fingerprints.get(&record.fingerprint) {
                                item.match_level = Some("exists".into());
                                item.note = Some(format!("Same file as “{title}” in this list"));
                            }
                        }
                    }
                    fingerprints.insert(record.fingerprint, record.meta.title.clone());
                    item.title = record.meta.title;
                    item.artist = record.meta.artist;
                    item.album = record.meta.album;
                    item.duration = Some(record.meta.duration);
                    item.artwork_id = record.artwork_id;
                }
                Err(error) => {
                    item.status = "failed".into();
                    item.note = Some(error.to_string());
                }
            }
            store::add_item(&self.db.lock(), &mut item)?;
            reporter.step(&item);
            Ok(())
        })?;
        reporter.flush();
        Ok(())
    }

    // ---- Online ----------------------------------------------------------

    /// Looks up one or more pasted links.
    pub fn read_links(self: &Arc<Self>, text: &str) -> Result<i64> {
        let mut found: Vec<String> = text.split_whitespace().map(String::from).collect();
        let mut seen = HashSet::new();
        found.retain(|l| seen.insert(l.clone()));
        if found.is_empty() {
            return Err(Error::msg("Please paste a link"));
        }
        if found.len() > 200 {
            return Err(Error::msg("Please paste no more than 200 links at once"));
        }
        if found.len() == 1 {
            links::identify(&found[0])?;
        }
        let name = match found.as_slice() {
            [one] => one.trim_start_matches("https://").trim_start_matches("http://").to_string(),
            many => format!("{} links", many.len()),
        };
        let batch = store::create_batch(
            &self.db.lock(),
            &NewBatch {
                source: "url",
                name: &name,
                url: (found.len() == 1).then(|| found[0].as_str()),
                artwork_url: None,
                origin: None,
                state: "reading",
                options: Options::default(),
            },
        )?;
        self.announce(batch, vec![]);
        let this = self.clone();
        let _ = self.lookups.send(Box::new(move || {
            this.reading(batch, |imports, cancel| imports.look_up_links(batch, &found, cancel));
        }));
        Ok(batch)
    }

    fn look_up_links(&self, batch: i64, found: &[String], cancel: &AtomicBool) -> Result<()> {
        let stop = || cancel.load(Ordering::Acquire);
        let library = Library::load(&self.db.lock())?;
        let mut reporter = self.reporter(batch);
        // After what is there already, when failed links are looked up again.
        let mut position: i64 = self.db.lock().query_row(
            "SELECT COALESCE(MAX(position), -1) + 1 FROM import_items WHERE batch_id = ?",
            [batch],
            |r| r.get(0),
        )?;
        let alone = found.len() == 1 && position == 0;
        for link in found {
            if stop() {
                return Ok(());
            }
            match links::look_up(&self.accounts, link, &stop) {
                Ok(result) => {
                    if let (Some(list), true) = (&result.list, alone) {
                        let service = result.items.first().map_or("web", |i| i.service);
                        let origin = format!("{service}:{}:{}", list.kind, list.id);
                        self.db.lock().execute(
                            "UPDATE import_batches SET name = ?, url = COALESCE(?, url),
                                    artwork_url = ?, origin = ? WHERE id = ?",
                            rusqlite::params![list.name, list.url, list.artwork_url, origin, batch],
                        )?;
                    } else if let ([item], true) = (result.items.as_slice(), alone) {
                        self.db.lock().execute(
                            "UPDATE import_batches SET name = ? WHERE id = ?",
                            rusqlite::params![item.title, batch],
                        )?;
                    }
                    for remote in result.items {
                        let item = self.add_remote(batch, position, remote, &library)?;
                        position += 1;
                        reporter.change(&item);
                    }
                }
                Err(error) => {
                    let mut item = Item {
                        batch_id: batch,
                        position,
                        kind: "link".into(),
                        status: "failed".into(),
                        title: link.clone(),
                        url: Some(link.clone()),
                        note: Some(error.to_string()),
                        ..Default::default()
                    };
                    position += 1;
                    store::add_item(&self.db.lock(), &mut item)?;
                    reporter.change(&item);
                }
            }
        }
        reporter.flush();
        Ok(())
    }

    /// Reads a playlist or other list from a connected account.
    pub fn read_list(
        self: &Arc<Self>,
        service: Service,
        list: RemoteList,
    ) -> Result<i64> {
        if !self.accounts.is_connected(service) {
            return Err(Error::msg(format!("Please connect {} first", service.name())));
        }
        let name = match list.kind.as_str() {
            "liked" => format!("Liked Songs ({})", service.name()),
            "artists" => format!("{} ({})", list.name, service.name()),
            _ => list.name.clone(),
        };
        let batch = store::create_batch(
            &self.db.lock(),
            &NewBatch {
                source: service.key(),
                name: &name,
                url: list.url.as_deref(),
                artwork_url: list.artwork_url.as_deref(),
                origin: Some(&format!("{}:{}:{}", service.key(), list.kind, list.id)),
                state: "reading",
                options: list_options(&list.kind, &name),
            },
        )?;
        self.announce(batch, vec![]);
        let this = self.clone();
        let _ = self.lookups.send(Box::new(move || {
            this.reading(batch, |imports, cancel| {
                let stop = || cancel.load(Ordering::Acquire);
                let library = Library::load(&imports.db.lock())?;
                let mut reporter = imports.reporter(batch);
                let (mut position, mut problem) = (0, None);
                let mut found = |remote: Remote, total: usize| {
                    reporter.steps = (total > 0).then_some(Steps { done: position as usize + 1, total });
                    match imports.add_remote(batch, position, remote, &library) {
                        Ok(item) => reporter.change(&item),
                        Err(error) => problem = Some(error),
                    }
                    position += 1;
                };
                let accounts = &imports.accounts;
                match service {
                    Service::Spotify => spotify::read(accounts, &list.kind, &list.id, &stop, &mut found),
                    Service::Soundcloud => {
                        soundcloud::read(accounts, &list.kind, &list.id, &stop, &mut found)
                    }
                    Service::Youtube => youtube::read(accounts, &list.kind, &list.id, &stop, &mut found),
                }?;
                reporter.flush();
                problem.map_or(Ok(()), Err)
            });
        }));
        Ok(batch)
    }

    /// Imports a list that was copied from a page or an app, or that comes from
    /// the user's own copy of their data.
    pub fn read_songs(self: &Arc<Self>, list: SongList) -> Result<i64> {
        let service = Service::ALL
            .into_iter()
            .find(|s| s.key() == list.service)
            .ok_or_else(|| Error::msg("Unknown service"))?;
        let mut songs = list.songs;
        songs.retain(|s| lists::song_identity(&s.url).is_some_and(|(of, ..)| of == service.key()));
        if songs.is_empty() {
            return Err(Error::msg("There are no songs in this list"));
        }
        let unknown = songs.iter().filter(|s| s.title.is_none()).count();
        if unknown > MOST_LOOKUPS {
            return Err(Error::msg(format!(
                "These are {unknown} links without titles. Please copy no more than {MOST_LOOKUPS} at once.",
            )));
        }
        if service == Service::Soundcloud {
            for song in &mut songs {
                if let Some(title) = song.title.take() {
                    let (title, artist) = links::split_upload_title(&title, song.artist.as_deref());
                    (song.title, song.artist) = (Some(title), artist);
                }
            }
        }
        let kind = if list.kind == "liked" { "liked" } else { "playlist" };
        let name = match (kind, list.name.trim()) {
            ("liked", _) => format!("Liked Songs ({})", service.name()),
            (_, "") => return Err(Error::msg("Please give the playlist a name")),
            (_, name) => name.chars().take(200).collect(),
        };
        // Without an id, the name says which list it is.
        let id = if list.id.is_empty() { format!("copied:{name}") } else { list.id };
        let batch = store::create_batch(
            &self.db.lock(),
            &NewBatch {
                source: service.key(),
                name: &name,
                url: list.url.filter(|u| links::service(u) == Some(service.key())).as_deref(),
                artwork_url: None,
                origin: Some(&format!("{}:{kind}:{id}", service.key())),
                state: "reading",
                options: list_options(kind, &name),
            },
        )?;
        self.announce(batch, vec![]);
        let this = self.clone();
        let _ = self.lookups.send(Box::new(move || {
            this.reading(batch, |imports, cancel| imports.look_up_songs(batch, service, songs, cancel));
        }));
        Ok(batch)
    }

    fn look_up_songs(
        &self,
        batch: i64,
        service: Service,
        songs: Vec<lists::Song>,
        cancel: &AtomicBool,
    ) -> Result<()> {
        let stop = || cancel.load(Ordering::Acquire);
        let library = Library::load(&self.db.lock())?;
        let mut reporter = self.reporter(batch);
        reporter.expect(songs.len());
        for (position, song) in songs.into_iter().enumerate() {
            if stop() {
                return Ok(());
            }
            let Some((_, id, url)) = lists::song_identity(&song.url) else { continue };
            let remote = match song.title {
                Some(title) => Ok(Remote {
                    service: service.key(),
                    id,
                    title,
                    artist: song.artist,
                    album: song.album,
                    duration: song.duration,
                    artwork_url: song.artwork_url.filter(|u| u.starts_with("https://")),
                    url: url.clone(),
                    ..Default::default()
                }),
                None => links::look_up(&self.accounts, &url, &stop).and_then(|mut found| {
                    found.items.pop().ok_or_else(|| Error::msg("Nothing was found behind this link"))
                }),
            };
            let position = position as i64;
            let item = match remote {
                Ok(remote) => self.add_remote(batch, position, remote, &library)?,
                Err(error) => {
                    let mut item = Item {
                        batch_id: batch,
                        position,
                        kind: "link".into(),
                        status: "failed".into(),
                        title: url.clone(),
                        url: Some(url),
                        note: Some(error.to_string()),
                        ..Default::default()
                    };
                    store::add_item(&self.db.lock(), &mut item)?;
                    item
                }
            };
            reporter.step(&item);
        }
        reporter.flush();
        Ok(())
    }

    fn add_remote(&self, batch: i64, position: i64, remote: Remote, library: &Library) -> Result<Item> {
        let artwork_id = remote.artwork.as_ref().and_then(|data| {
            self.artwork.store(&self.db, data, self.settings.get().artwork_size).ok()
        });
        let found = (!remote.is_artist)
            .then(|| {
                library.find_online(
                    remote.service,
                    &remote.title,
                    remote.artist.as_deref(),
                    remote.duration,
                )
            })
            .flatten();
        let mut item = Item {
            batch_id: batch,
            position,
            kind: match (remote.is_artist, remote.access) {
                (true, _) => "artist",
                (_, Access::Download) => "download",
                (_, Access::LinkOnly) => "link",
            }
            .into(),
            status: "ready".into(),
            title: remote.title,
            artist: remote.artist,
            album: remote.album,
            duration: remote.duration,
            artwork_id,
            artwork_url: remote.artwork_url,
            service: Some(remote.service.into()),
            service_id: Some(remote.id),
            url: Some(remote.url),
            offered: remote.offered,
            note: remote.note,
            match_id: found.map(|(id, _)| id),
            match_level: found.map(|(_, level)| {
                match level {
                    Level::Good => "good",
                    Level::Check => "check",
                }
                .into()
            }),
            ..Default::default()
        };
        let conn = self.db.lock();
        // What the user or an earlier import settled does not have to be asked again.
        if item.match_level.as_deref() != Some("good") {
            if let Some(track) = store::settled_match(&conn, &item)? {
                item.match_id = Some(track);
                item.match_level = Some("chosen".into());
            }
        }
        if item.kind == "artist" && store::library_artist(&conn, &item.title)?.is_some() {
            item.note = Some("In your library".into());
        }
        store::add_item(&conn, &mut item)?;
        Ok(item)
    }

    // ---- Importing -------------------------------------------------------

    /// Imports the picked items. The rest stays available for later.
    pub fn start(self: &Arc<Self>, batch: i64, items: &[i64], mut options: Options) -> Result<()> {
        let conn = self.db.lock();
        let current = store::batch(&conn, batch)?;
        if matches!(current.state.as_str(), "reading" | "running") {
            return Err(Error::msg("This import is still busy"));
        }
        let wanted: HashSet<i64> = items.iter().copied().collect();
        let mut picked = store::items(&conn, batch)?;
        picked.retain(|i| wanted.contains(&i.id) && matches!(i.status.as_str(), "ready" | "failed"));
        if picked.is_empty() {
            return Err(Error::msg("Please pick at least one item"));
        }
        let downloads = picked.iter().any(|i| i.kind == "download");
        if downloads && !options.rights {
            return Err(Error::msg("Please confirm that you may download these files"));
        }
        // These belong to the import, not to the form the options come from.
        options.roots = current.options.roots;
        if options.playlist == current.options.playlist {
            options.first_index = current.options.first_index;
        } else {
            options.first_index = None;
        }
        store::set_options(&conn, batch, &options)?;
        store::set_state(&conn, batch, "running", None)?;
        drop(conn);
        self.announce(batch, vec![]);

        // Registered now, so that it can be cancelled while it still waits.
        let cancel = self.cancel_flag(batch);
        let this = self.clone();
        let files = picked.iter().any(|i| i.kind == "file");
        let task: Task = Box::new(move || this.run(batch, picked, &options, &cancel));
        if files {
            (self.files)(task);
        } else if downloads {
            let _ = self.downloads.send(task);
        } else {
            let _ = self.lookups.send(task);
        }
        Ok(())
    }

    /// Tries everything that failed once more.
    pub fn retry(self: &Arc<Self>, batch: i64) -> Result<()> {
        let (options, failed, unread) = {
            let conn = self.db.lock();
            let current = store::batch(&conn, batch)?;
            let mut failed = store::items(&conn, batch)?;
            failed.retain(|i| i.status == "failed");
            // Links that could not be looked up have to be looked up first.
            let unread: Vec<Item> = failed.iter().filter(|i| i.service.is_none() && i.kind == "link").cloned().collect();
            (current.options, failed, unread)
        };
        if !unread.is_empty() {
            // The rest waits in the review until the links have been read.
            self.db.lock().execute(
                "UPDATE import_items SET status = 'ready', note = NULL
                 WHERE batch_id = ? AND status = 'failed' AND (kind <> 'link' OR service IS NOT NULL)",
                [batch],
            )?;
            let links: Vec<&str> = unread.iter().filter_map(|i| i.url.as_deref()).collect();
            self.look_up_again(batch, links.iter().map(|l| l.to_string()).collect(), &unread)?;
            return Ok(());
        }
        let ids: Vec<i64> = failed.iter().map(|i| i.id).collect();
        self.start(batch, &ids, options)
    }

    fn look_up_again(self: &Arc<Self>, batch: i64, links: Vec<String>, old: &[Item]) -> Result<()> {
        {
            let conn = self.db.lock();
            for item in old {
                conn.execute("DELETE FROM import_items WHERE id = ?", [item.id])?;
            }
            store::set_state(&conn, batch, "reading", None)?;
        }
        self.announce(batch, vec![]);
        let this = self.clone();
        let _ = self.lookups.send(Box::new(move || {
            this.reading(batch, |imports, cancel| imports.look_up_links(batch, &links, cancel));
        }));
        Ok(())
    }

    fn run(&self, batch: i64, items: Vec<Item>, options: &Options, cancel: &AtomicBool) {
        let result = self.import_items(batch, items, options, cancel);
        self.cancels.lock().remove(&batch);
        let result = result.and_then(|()| {
            let mut conn = self.db.lock();
            if options.like {
                let current = store::batch(&conn, batch)?;
                store::like_imported(&mut conn, &current)?;
            }
            store::fill_playlist(&mut conn, batch)
        });
        let error = match result {
            Err(error) => {
                log::error!("import {batch} stopped: {error}");
                Some(error.to_string())
            }
            Ok(()) if cancel.load(Ordering::Acquire) => Some("Stopped before it was finished".into()),
            Ok(()) => None,
        };
        {
            let conn = self.db.lock();
            let _ = conn.execute(
                "UPDATE import_items SET status = 'ready', note = NULL WHERE batch_id = ? AND status = 'working'",
                [batch],
            );
            if let Err(error) = store::set_state(&conn, batch, "done", error.as_deref()) {
                log::error!("import {batch}: {error}");
            }
        }
        self.match_saved();
        (self.notify)(Notice::Songs);
        self.announce(batch, vec![]);
    }

    fn import_items(
        &self,
        batch: i64,
        items: Vec<Item>,
        options: &Options,
        cancel: &AtomicBool,
    ) -> Result<()> {
        let mut context = self.context();
        context.settings.duplicates = match (options.skip_duplicates, context.settings.duplicates) {
            (false, _) => DuplicateMode::Off,
            (true, DuplicateMode::Off) => DuplicateMode::Exact,
            (true, mode) => mode,
        };
        let mut reporter = self.reporter(batch);
        reporter.expect(items.len());
        let (files, others): (Vec<Item>, Vec<Item>) = items.into_iter().partition(|i| i.kind == "file");
        if !files.is_empty() {
            self.import_files(&context, files, options, cancel, &mut reporter)?;
        }
        for mut item in others {
            if cancel.load(Ordering::Acquire) {
                break;
            }
            let known = matches!(item.match_level.as_deref(), Some("good" | "chosen"));
            if item.kind == "download" && known && options.skip_duplicates {
                item.status = "duplicate".into();
                item.track_id = item.match_id;
                item.note = Some("Already in your library".into());
            } else if item.kind == "download" {
                item.status = "working".into();
                item.note = None;
                store::set_status(&self.db.lock(), &item)?;
                reporter.change(&item);
                match self.download(&context, &mut item, cancel, &mut reporter) {
                    Ok(()) => {}
                    Err(_) if cancel.load(Ordering::Acquire) => item.status = "ready".into(),
                    Err(error) => {
                        item.status = "failed".into();
                        item.note = Some(error.to_string());
                    }
                }
                item.progress = None;
            } else {
                self.save_link(&mut item)?;
            }
            store::set_status(&self.db.lock(), &item)?;
            reporter.step(&item);
        }
        reporter.flush();
        Ok(())
    }

    fn import_files(
        &self,
        context: &Context,
        mut items: Vec<Item>,
        options: &Options,
        cancel: &AtomicBool,
        reporter: &mut Reporter,
    ) -> Result<()> {
        if options.watch && !options.copy {
            for root in options.roots.iter().map(Path::new).filter(|r| r.is_dir()) {
                import::add_music_folder(&self.db, root)?;
            }
        }
        let paths: Vec<PathBuf> =
            items.iter().map(|i| PathBuf::from(i.path.as_deref().unwrap_or(""))).collect();
        import::allow_again(context, &paths)?;
        let mut announced = Instant::now();
        import::read_files(context, &paths, cancel, &mut |index, file| {
            let outcome = match file.record {
                Ok(record) => import::commit(
                    context,
                    &file.source,
                    record,
                    options.copy,
                    context.settings.duplicates,
                )?,
                Err(error) => Outcome::Failed(error.to_string()),
            };
            let item = &mut items[index];
            settle(item, outcome);
            store::set_status(&self.db.lock(), item)?;
            reporter.step(item);
            // Let songs show up while a large import is still running.
            if announced.elapsed() > Duration::from_secs(3) {
                announced = Instant::now();
                (self.notify)(Notice::Songs);
            }
            Ok(())
        })
    }

    fn download(
        &self,
        context: &Context,
        item: &mut Item,
        cancel: &AtomicBool,
        reporter: &mut Reporter,
    ) -> Result<()> {
        let url = item.url.clone().unwrap_or_default();
        let folder = download::tempdir()?;
        let stop = || cancel.load(Ordering::Acquire);
        let path = {
            let shown = &mut *item;
            download::fetch(&url, &folder.0, &stop, &mut |progress| {
                shown.progress = Some(progress);
                reporter.change(shown);
            })?
        };
        let mut record = import::read_file(context, &path)
            .map_err(|e| Error::msg(format!("The downloaded file cannot be used: {e}")))?;

        // Use what the website says about the file where its tags say nothing.
        let meta = &mut record.meta;
        let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        if meta.artist.is_none() {
            if meta.title == stem || meta.title == stem.replace('_', " ") {
                meta.title = item.title.clone();
            }
            meta.artist = item.artist.clone();
        }
        meta.album = meta.album.take().or(item.album.clone());
        if record.artwork_id.is_none() && item.service.as_deref() == Some("archive") {
            record.artwork_id = item
                .artwork_url
                .as_deref()
                .and_then(|url| http::open(url).ok())
                .filter(|r| r.status().is_success())
                .and_then(|mut r| r.body_mut().with_config().limit(10 * 1024 * 1024).read_to_vec().ok())
                .and_then(|data| {
                    self.artwork.store(&self.db, &data, context.settings.artwork_size).ok()
                });
        }
        settle(item, import::commit(context, &path, record, true, context.settings.duplicates)?);
        Ok(())
    }

    /// Online songs become the song they were matched with, or one that the
    /// service plays.
    fn save_link(&self, item: &mut Item) -> Result<()> {
        let mut conn = self.db.lock();
        if item.kind == "artist" {
            store::save_online_artist(&conn, item)?;
            item.status = "linked".into();
            return Ok(());
        }
        // Uncertain matches only count once the user has confirmed them.
        let sure = item.match_level.as_deref().is_some_and(|l| l == "good" || l == "chosen");
        item.track_id = item.match_id.filter(|_| sure);
        let song = store::save_online_song(&conn, item, item.track_id)?;
        let Some(track) = item.track_id else {
            item.track_id = Some(store::entry(&conn, song)?);
            item.status = "linked".into();
            return Ok(());
        };
        // Other playlists may have the song from the service.
        let replaced = store::link_song(&mut conn, song, track)?;
        drop(conn);
        self.replaced(replaced);
        item.status = "matched".into();
        Ok(())
    }

    fn replaced(&self, entries: impl IntoIterator<Item = (i64, i64)>) {
        let entries: Vec<_> = entries.into_iter().collect();
        if !entries.is_empty() {
            (self.notify)(Notice::Replaced(entries));
        }
    }

    /// Files that were added since take the place of what services played.
    pub fn match_saved(&self) {
        let found = store::match_saved(&mut self.db.lock());
        match found {
            Ok(found) if found.is_empty() => {}
            Ok(found) => {
                let count = found.len();
                self.replaced(found);
                (self.notify)(Notice::Found(count));
            }
            Err(error) => log::error!("matching saved songs: {error}"),
        }
    }

    /// The user says which song in the library an online song is.
    pub fn link(&self, song: i64, track: i64) -> Result<()> {
        let replaced = store::link_song(&mut self.db.lock(), song, track)?;
        self.replaced(replaced);
        (self.notify)(Notice::Songs);
        Ok(())
    }

    /// The user says which song in the library an item is, or that the
    /// suggested one is wrong. This also works after the import.
    pub fn set_match(&self, item: i64, track: Option<i64>) -> Result<Item> {
        let (item, replaced) = {
            let mut conn = self.db.lock();
            let current = store::set_match(&conn, item, track)?;
            match track {
                Some(track) if current.status == "linked" => {
                    let replaced = store::settle_link(&mut conn, &current, track)?;
                    (store::get_item(&conn, item)?, replaced)
                }
                _ => return Ok(current),
            }
        };
        self.replaced(replaced);
        (self.notify)(Notice::Songs);
        self.announce(item.batch_id, vec![]);
        Ok(item)
    }

    /// Confirms every match the user was asked to check.
    pub fn accept_matches(&self, batch: i64) -> Result<Vec<Item>> {
        let mut conn = self.db.lock();
        let mut replaced = Vec::new();
        for item in store::items(&conn, batch)? {
            let (Some(track), Some("check")) = (item.match_id, item.match_level.as_deref()) else {
                continue;
            };
            let item = store::set_match(&conn, item.id, Some(track))?;
            if item.status == "linked" {
                replaced.extend(store::settle_link(&mut conn, &item, track)?);
            }
        }
        let items = store::items(&conn, batch)?;
        drop(conn);
        self.replaced(replaced);
        (self.notify)(Notice::Songs);
        self.announce(batch, vec![]);
        Ok(items)
    }

    pub fn playlists_changed(&self) {
        (self.notify)(Notice::Playlists);
    }

    /// Keeps the result of an import that was started without a review.
    pub fn record(&self, summary: &Summary, name: &str, source: &str) -> Result<Option<i64>> {
        if summary.files.is_empty() {
            return Ok(None);
        }
        let batch = {
            let mut conn = self.db.lock();
            let tx = conn.transaction()?;
            let new = NewBatch {
                source,
                name,
                url: None,
                artwork_url: None,
                origin: None,
                state: "done",
                options: Options::default(),
            };
            let batch = store::create_batch(&tx, &new)?;
            for file in &summary.files {
                let mut item = file_item(batch, file.index as i64, Path::new(&file.path));
                item.title = file.title.clone();
                item.artist = file.artist.clone();
                settle(&mut item, file.outcome.clone());
                store::add_item(&tx, &mut item)?;
            }
            tx.commit()?;
            batch
        };
        self.announce(batch, vec![]);
        Ok(Some(batch))
    }
}

/// How a ticked list is imported: as a playlist, and likes are liked as well.
fn list_options(kind: &str, name: &str) -> Options {
    Options {
        auto: true,
        like: kind == "liked",
        playlist: match kind {
            "artists" => Destination::None,
            _ => Destination::New { name: name.into() },
        },
        ..Default::default()
    }
}

fn file_item(batch: i64, position: i64, path: &Path) -> Item {
    Item {
        batch_id: batch,
        position,
        kind: "file".into(),
        status: "ready".into(),
        title: import::file_name(path),
        path: Some(import::display_path(path)),
        ..Default::default()
    }
}

fn settle(item: &mut Item, outcome: Outcome) {
    item.track_id = outcome.track();
    (item.status, item.note) = match outcome {
        Outcome::Added(_) => ("added".into(), None),
        Outcome::Relinked(_) => ("added".into(), Some("Replaced a missing file".into())),
        Outcome::Duplicate(_, why) => ("duplicate".into(), Some(why)),
        Outcome::Failed(why) => ("failed".into(), Some(why)),
    };
}
