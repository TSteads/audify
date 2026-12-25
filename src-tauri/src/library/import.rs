//! Importing and rescanning music.
//!
//! Files are read (tags, artwork, fingerprint) on a few worker threads. One
//! consumer thread then resolves duplicates, copies files when asked to, and
//! writes to the database.

use std::collections::HashSet;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant, UNIX_EPOCH};

use parking_lot::Mutex;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use walkdir::WalkDir;

use super::artwork::ArtworkStore;
use super::metadata::{self, Metadata};
use super::store::{self, FileRecord};
use super::{fold, is_audio_file};
use crate::db::{now_ms, Db};
use crate::error::{Error, Result};
use crate::settings::{DuplicateMode, Settings};

const WORKERS: usize = 4;

/// Held while a file is compared with the library and added to it, so that two
/// imports running side by side cannot add the same song twice.
static COMMIT: Mutex<()> = Mutex::new(());

pub enum Job {
    Import {
        paths: Vec<PathBuf>,
        copy: bool,
        /// Add everything imported to this playlist.
        playlist: Option<i64>,
        /// Remember imported folders and pick up new songs from them later.
        watch: bool,
    },
    /// Rescans the music folders and checks every known file.
    Rescan {
        /// The user asked for it, rather than a timer or the start of the app.
        requested: bool,
    },
    /// Anything else that has to wait its turn, such as a reviewed import.
    Task(Box<dyn FnOnce() + Send>),
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub rescan: bool,
    pub phase: &'static str,
    pub total: usize,
    pub done: usize,
    pub added: usize,
    pub current: String,
}

/// What happened to one file.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Added(i64),
    /// Its song was known, but its file had been moved.
    Relinked(i64),
    /// It was in the library already.
    Duplicate(i64, String),
    Failed(String),
}

impl Outcome {
    pub fn track(&self) -> Option<i64> {
        match self {
            Self::Added(id) | Self::Relinked(id) | Self::Duplicate(id, _) => Some(*id),
            Self::Failed(_) => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct FileResult {
    /// Position in the list of files the import was given.
    pub index: usize,
    pub path: String,
    pub title: String,
    pub artist: Option<String>,
    pub outcome: Outcome,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub rescan: bool,
    pub added: usize,
    pub updated: usize,
    /// Known songs whose moved file was found again.
    pub relinked: usize,
    pub newly_missing: usize,
    /// The songs behind `newly_missing`. Those found elsewhere are taken off again.
    #[serde(skip)]
    pub lost: HashSet<i64>,
    pub duplicate_count: usize,
    pub failed_count: usize,
    /// Every file that was looked at, for the import history.
    #[serde(skip)]
    pub files: Vec<FileResult>,
    /// Where the interface finds the details.
    pub batch_id: Option<i64>,
    /// What was imported, in words.
    #[serde(skip)]
    pub name: String,
    pub cancelled: bool,
    pub error: Option<String>,
}

impl Summary {
    fn fail(&mut self, path: &Path, reason: String) {
        self.failed_count += 1;
        self.files.push(FileResult {
            index: self.files.len(),
            path: display_path(path),
            title: file_name(path),
            artist: None,
            outcome: Outcome::Failed(reason),
        });
    }
    pub fn changed_library(&self) -> bool {
        self.added + self.updated + self.relinked + self.newly_missing > 0
    }
}

pub struct Context {
    pub db: Arc<Db>,
    pub artwork: ArtworkStore,
    pub settings: Settings,
}

/// A file that has been read and is ready to be added.
pub struct Prepared {
    pub source: PathBuf,
    pub record: Result<FileRecord>,
}

pub fn display_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    text.strip_prefix(r"\\?\").unwrap_or(&text).to_string()
}

/// Identifies a file by its size and three 64 KB samples. Far quicker than
/// hashing whole files, and different songs never share all of these.
pub fn fingerprint(path: &Path) -> Result<String> {
    const SAMPLE: u64 = 64 * 1024;
    let mut file = fs::File::open(path)?;
    let size = file.metadata()?.len();
    let mut hasher = blake3::Hasher::new();
    hasher.update(&size.to_le_bytes());
    let mut buffer = Vec::with_capacity(SAMPLE as usize);
    for start in [0, (size / 2).saturating_sub(SAMPLE / 2), size.saturating_sub(SAMPLE)] {
        file.seek(SeekFrom::Start(start))?;
        buffer.clear();
        (&mut file).take(SAMPLE).read_to_end(&mut buffer)?;
        hasher.update(&buffer);
    }
    Ok(hasher.finalize().to_hex()[..32].to_string())
}

pub fn file_stamp(path: &Path) -> Result<(i64, i64)> {
    let info = fs::metadata(path)?;
    let modified = info
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    Ok((info.len() as i64, modified))
}

pub fn read_file(ctx: &Context, path: &Path) -> Result<FileRecord> {
    let (file_size, modified_at) = file_stamp(path)?;
    if file_size == 0 {
        return Err(Error::msg("The file is empty"));
    }
    let details =
        metadata::read(path, ctx.settings.infer_from_filename, ctx.settings.folder_artwork)?;
    let artwork_id = details.artwork.and_then(|data| {
        ctx.artwork
            .store(&ctx.db, &data, ctx.settings.artwork_size)
            .map_err(|e| log::warn!("unreadable artwork in {}: {e}", path.display()))
            .ok()
    });
    Ok(FileRecord {
        path: display_path(path),
        managed: false,
        fingerprint: fingerprint(path)?,
        file_size,
        modified_at,
        meta: details.meta,
        artwork_id,
    })
}

/// Runs a job to completion. `report` is called with progress at a steady rate.
pub fn run(ctx: &Context, job: Job, cancel: &AtomicBool, report: &dyn Fn(Progress)) -> Summary {
    let rescanning = matches!(job, Job::Rescan { .. });
    let mut summary = Summary { rescan: rescanning, ..Default::default() };
    let result = match job {
        Job::Import { paths, copy, playlist, watch } => {
            import(ctx, &paths, copy, playlist, watch, cancel, report, &mut summary)
        }
        Job::Rescan { .. } => rescan(ctx, cancel, report, &mut summary),
        Job::Task(task) => {
            task();
            Ok(())
        }
    };
    if let Err(error) = result {
        log::error!("import failed: {error}");
        summary.error = Some(error.to_string());
    }
    summary.cancelled = cancel.load(Ordering::Relaxed);
    summary
}

#[allow(clippy::too_many_arguments)]
fn import(
    ctx: &Context,
    paths: &[PathBuf],
    copy: bool,
    playlist: Option<i64>,
    watch: bool,
    cancel: &AtomicBool,
    report: &dyn Fn(Progress),
    summary: &mut Summary,
) -> Result<()> {
    report(Progress { phase: "finding", ..Default::default() });
    summary.name = match paths {
        [one] => file_name(one),
        many => format!("{} files and folders", many.len()),
    };
    let mut files = Vec::new();
    for path in paths {
        if path.is_dir() {
            collect(path, &mut files, cancel);
            if watch && !copy {
                add_music_folder(&ctx.db, path)?;
            }
        } else if is_audio_file(path) {
            files.push(path.clone());
        } else if path.exists() {
            summary.fail(path, "This file type is not supported".into());
        } else {
            summary.fail(path, "The file could not be found".into());
        }
    }
    allow_again(ctx, &files)?;
    let first = summary.files.len();
    add_files(ctx, files, copy, cancel, report, summary)?;
    if let Some(playlist) = playlist {
        let ids: Vec<i64> =
            summary.files[first..].iter().filter_map(|f| f.outcome.track()).collect();
        crate::playlists::add_tracks(&mut ctx.db.lock(), playlist, &ids)?;
    }
    Ok(())
}

/// Importing something on purpose undoes an earlier removal.
pub fn allow_again(ctx: &Context, files: &[PathBuf]) -> Result<()> {
    let mut conn = ctx.db.lock();
    let tx = conn.transaction()?;
    for file in files {
        tx.prepare_cached("DELETE FROM excluded_files WHERE path = ?")?
            .execute([display_path(file)])?;
    }
    tx.commit()?;
    Ok(())
}

pub fn collect(dir: &Path, files: &mut Vec<PathBuf>, cancel: &AtomicBool) {
    for entry in WalkDir::new(dir).follow_links(false).sort_by_file_name() {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        match entry {
            Ok(entry) if entry.file_type().is_file() && is_audio_file(entry.path()) => {
                // Our own half-written tag files are never music.
                if !entry.file_name().to_string_lossy().starts_with(".audify-") {
                    files.push(entry.into_path());
                }
            }
            Ok(_) => {}
            Err(error) => log::warn!("skipped while scanning: {error}"),
        }
    }
}

/// Reads files on several threads. `handle` gets each one as it is finished,
/// so not in order.
pub fn read_files(
    ctx: &Context,
    files: &[PathBuf],
    cancel: &AtomicBool,
    handle: &mut dyn FnMut(usize, Prepared) -> Result<()>,
) -> Result<()> {
    let next = AtomicUsize::new(0);
    let (tx, rx) = mpsc::sync_channel::<(usize, Prepared)>(WORKERS * 4);
    std::thread::scope(|scope| -> Result<()> {
        for _ in 0..WORKERS.min(files.len()) {
            let tx = tx.clone();
            let next = &next;
            scope.spawn(move || loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                if index >= files.len() || cancel.load(Ordering::Relaxed) {
                    break;
                }
                let source = files[index].clone();
                let record = read_file(ctx, &source);
                if tx.send((index, Prepared { source, record })).is_err() {
                    break;
                }
            });
        }
        drop(tx);
        // Moving the receiver in here means returning early also stops the workers.
        for (index, item) in rx {
            handle(index, item)?;
        }
        Ok(())
    })
}

/// Adds files to the library and records what happened to each of them.
fn add_files(
    ctx: &Context,
    files: Vec<PathBuf>,
    copy: bool,
    cancel: &AtomicBool,
    report: &dyn Fn(Progress),
    summary: &mut Summary,
) -> Result<()> {
    let total = files.len();
    let rescan = summary.rescan;
    let first = summary.files.len();
    let mut last_report = Instant::now() - Duration::from_secs(1);
    let mut done = 0;
    read_files(ctx, &files, cancel, &mut |index, item| {
        done += 1;
        if last_report.elapsed() > Duration::from_millis(90) {
            last_report = Instant::now();
            report(Progress {
                rescan,
                phase: "reading",
                total,
                done,
                added: summary.added,
                current: file_name(&item.source),
            });
        }
        let path = display_path(&item.source);
        let (title, artist, outcome) = match item.record {
            Ok(record) => {
                let (title, artist) = (record.meta.title.clone(), record.meta.artist.clone());
                (title, artist, commit(ctx, &item.source, record, copy, ctx.settings.duplicates)?)
            }
            Err(error) => (file_name(&item.source), None, Outcome::Failed(error.to_string())),
        };
        match &outcome {
            Outcome::Added(_) => summary.added += 1,
            Outcome::Failed(_) => summary.failed_count += 1,
            Outcome::Duplicate(..) => summary.duplicate_count += 1,
            Outcome::Relinked(id) => {
                if summary.lost.remove(id) {
                    summary.newly_missing -= 1;
                }
                summary.relinked += 1;
            }
        }
        summary.files.push(FileResult { index: first + index, path, title, artist, outcome });
        Ok(())
    })?;
    // Threads finish out of order; keep the order the files were given in.
    summary.files[first..].sort_by_key(|f| f.index);
    Ok(())
}

pub fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

pub enum Existing {
    SamePath(i64),
    SameContent { id: i64, path: String, title: String },
    Similar { id: i64, title: String, artist: String },
}

impl Existing {
    pub fn describe(&self) -> (i64, String) {
        match self {
            Self::SamePath(id) => (*id, "Already in your library".into()),
            Self::SameContent { id, title, .. } => (*id, format!("Same file as “{title}”")),
            Self::Similar { id, title, artist } => {
                (*id, format!("Same song as “{title}” by {artist}"))
            }
        }
    }
}

pub fn find_existing(
    conn: &Connection,
    record: &FileRecord,
    mode: DuplicateMode,
) -> Result<Option<Existing>> {
    if let Some(id) = conn
        .prepare_cached("SELECT id FROM tracks WHERE path = ?")?
        .query_row([&record.path], |r| r.get(0))
        .optional()?
    {
        return Ok(Some(Existing::SamePath(id)));
    }
    let same = conn
        .prepare_cached("SELECT id, path, title FROM tracks WHERE fingerprint = ? ORDER BY missing DESC")?
        .query_row([&record.fingerprint], |r| {
            Ok(Existing::SameContent { id: r.get(0)?, path: r.get(1)?, title: r.get(2)? })
        })
        .optional()?;
    if same.is_some() {
        return Ok(same);
    }
    if mode == DuplicateMode::Similar {
        let title = fold(&record.meta.title);
        let artist = fold(record.meta.artist.as_deref().unwrap_or(super::UNKNOWN_ARTIST));
        let mut stmt = conn.prepare_cached(
            "SELECT t.id, t.title, ar.name FROM tracks t JOIN artists ar ON ar.id = t.artist_id
             WHERE ar.key = ? AND ABS(t.duration - ?) < 2.0 AND t.online_id IS NULL",
        )?;
        let rows = stmt.query_map(params![artist, record.meta.duration], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
        })?;
        for row in rows {
            let (id, existing, artist) = row?;
            if fold(&existing) == title {
                return Ok(Some(Existing::Similar { id, title: existing, artist }));
            }
        }
    }
    Ok(None)
}

/// Adds one file that has been read, unless the library has it already.
pub fn commit(
    ctx: &Context,
    source: &Path,
    mut record: FileRecord,
    copy: bool,
    mode: DuplicateMode,
) -> Result<Outcome> {
    let _guard = COMMIT.lock();
    let mut moved = None;
    // On its own line, so that the database is free again inside the branch.
    let known = find_existing(&ctx.db.lock(), &record, mode)?;
    if let Some(known) = known {
        let (id, why) = known.describe();
        match known {
            Existing::SamePath(id) => {
                return Ok(if store::set_missing(&ctx.db.lock(), id, false)? {
                    Outcome::Relinked(id)
                } else {
                    Outcome::Duplicate(id, why)
                });
            }
            // The same file in a new place, while the old one is gone: it was moved.
            Existing::SameContent { path, .. } if !Path::new(&path).is_file() => moved = Some(id),
            Existing::SameContent { .. } if mode == DuplicateMode::Off => {}
            _ => return Ok(Outcome::Duplicate(id, why)),
        }
    }
    if copy {
        match copy_into_library(ctx, source, &record.meta) {
            Ok(target) => {
                record.modified_at = file_stamp(&target)?.1;
                record.path = display_path(&target);
                record.managed = true;
            }
            Err(error) => return Ok(Outcome::Failed(format!("Could not be copied: {error}"))),
        }
    }
    let mut conn = ctx.db.lock();
    if let Some(id) = moved {
        store::relink(&conn, id, &record)?;
        return Ok(Outcome::Relinked(id));
    }
    let tx = conn.transaction()?;
    let id = store::insert(&tx, &record)?;
    tx.commit()?;
    Ok(Outcome::Added(id))
}

/// Makes text safe to use as a Windows file or folder name.
pub fn safe_name(text: &str, fallback: &str) -> String {
    let cleaned: String = text
        .chars()
        .map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '_' } else { c })
        .take(80)
        .collect();
    let cleaned = cleaned.trim().trim_end_matches('.').trim_end();
    if cleaned.is_empty() {
        return fallback.to_string();
    }
    let stem = cleaned.split('.').next().unwrap_or("").to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit());
    if device {
        format!("_{cleaned}")
    } else {
        cleaned.to_string()
    }
}

/// Copies a file to `<library>/<artist>/<album>/<nn title>.<ext>`.
fn copy_into_library(ctx: &Context, source: &Path, meta: &Metadata) -> Result<PathBuf> {
    let artist = meta.album_artist.as_deref().or(meta.artist.as_deref()).unwrap_or("");
    let mut dir = PathBuf::from(&ctx.settings.library_path);
    dir.push(safe_name(artist, super::UNKNOWN_ARTIST));
    if let Some(album) = &meta.album {
        dir.push(safe_name(album, "Unknown album"));
    }
    fs::create_dir_all(&dir)?;

    let title = safe_name(&meta.title, "Untitled");
    let name = match (meta.disc_no, meta.track_no) {
        (Some(disc), Some(track)) if disc > 1 => format!("{disc}-{track:02} {title}"),
        (_, Some(track)) => format!("{track:02} {title}"),
        _ => title,
    };
    let ext = source.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();

    for attempt in 1..1000 {
        let suffix = if attempt == 1 { String::new() } else { format!(" ({attempt})") };
        let target = dir.join(format!("{name}{suffix}.{ext}"));
        // `create_new` guarantees an existing file is never overwritten.
        let mut output = match fs::OpenOptions::new().write(true).create_new(true).open(&target) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        };
        let copied = fs::File::open(source).and_then(|mut s| std::io::copy(&mut s, &mut output));
        drop(output);
        if let Err(error) = copied {
            let _ = fs::remove_file(&target);
            return Err(error.into());
        }
        return Ok(target);
    }
    Err(Error::msg("Too many files with the same name"))
}

pub fn add_music_folder(db: &Db, path: &Path) -> Result<()> {
    db.lock().execute(
        "INSERT OR IGNORE INTO music_folders (path, added_at) VALUES (?, ?)",
        params![display_path(path), now_ms()],
    )?;
    Ok(())
}

fn rescan(
    ctx: &Context,
    cancel: &AtomicBool,
    report: &dyn Fn(Progress),
    summary: &mut Summary,
) -> Result<()> {
    report(Progress { rescan: true, phase: "checking", ..Default::default() });

    let known: Vec<(i64, String, bool, i64, i64, bool)> = {
        let conn = ctx.db.lock();
        let mut stmt = conn
            .prepare(
                "SELECT id, path, managed, file_size, modified_at, missing FROM tracks
                 WHERE online_id IS NULL",
            )?;
        let rows = stmt.query_map([], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
        })?;
        rows.collect::<rusqlite::Result<_>>()?
    };

    // 1. Check every known file: gone, back again, or changed.
    let mut last_report = Instant::now();
    for (done, (id, path, managed, size, modified, missing)) in known.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Ok(());
        }
        if last_report.elapsed() > Duration::from_millis(90) {
            last_report = Instant::now();
            report(Progress {
                rescan: true,
                phase: "checking",
                total: known.len(),
                done,
                added: 0,
                current: file_name(Path::new(path)),
            });
        }
        let path = Path::new(path);
        match file_stamp(path) {
            Err(_) => {
                if store::set_missing(&ctx.db.lock(), *id, true)? {
                    summary.newly_missing += 1;
                    summary.lost.insert(*id);
                }
            }
            Ok(stamp) if stamp != (*size, *modified) => match read_file(ctx, path) {
                Ok(mut record) => {
                    record.managed = *managed;
                    let mut conn = ctx.db.lock();
                    let tx = conn.transaction()?;
                    store::refresh(&tx, *id, &record)?;
                    tx.commit()?;
                    summary.updated += 1;
                }
                Err(error) => summary.fail(path, error.to_string()),
            },
            Ok(_) if *missing => {
                store::set_missing(&ctx.db.lock(), *id, false)?;
                summary.relinked += 1;
            }
            Ok(_) => {}
        }
    }

    // 2. Look for new files in the music folders.
    let folders = music_folders(&ctx.db.lock())?;
    let mut files = Vec::new();
    for folder in &folders {
        let path = Path::new(&folder.path);
        if path.is_dir() {
            collect(path, &mut files, cancel);
        }
    }
    let skip: HashSet<String> = {
        let conn = ctx.db.lock();
        let mut stmt = conn.prepare("SELECT path FROM tracks UNION SELECT path FROM excluded_files")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        rows.map(|r| r.map(|p| p.to_lowercase())).collect::<rusqlite::Result<_>>()?
    };
    files.retain(|f| !skip.contains(&display_path(f).to_lowercase()));
    add_files(ctx, files, false, cancel, report, summary)?;

    ctx.db.lock().execute("UPDATE music_folders SET last_scan_at = ?", [now_ms()])?;
    let stale = store::prune(&ctx.db.lock())?;
    ctx.artwork.delete(&stale);
    Ok(())
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MusicFolder {
    pub id: i64,
    pub path: String,
    pub last_scan_at: Option<i64>,
    pub track_count: i64,
    pub available: bool,
}

pub fn music_folders(conn: &Connection) -> Result<Vec<MusicFolder>> {
    let mut stmt = conn.prepare_cached(
        "SELECT f.id, f.path, f.last_scan_at,
            (SELECT COUNT(*) FROM tracks t
              WHERE substr(t.path, 1, length(f.path) + 1) = rtrim(f.path, '\\') || '\\' COLLATE NOCASE)
         FROM music_folders f ORDER BY f.path",
    )?;
    let rows = stmt.query_map([], |r| {
        let path: String = r.get(1)?;
        Ok(MusicFolder {
            id: r.get(0)?,
            available: Path::new(&path).is_dir(),
            path,
            last_scan_at: r.get(2)?,
            track_count: r.get(3)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{queries, TrackSource};
    use crate::settings::SettingsStore;

    /// Writes a WAV with a sine wave; `pitch` makes the content unique.
    fn wav(path: &Path, seconds: u32, pitch: f32) {
        let rate = 8000u32;
        let samples = rate * seconds;
        let mut bytes = Vec::new();
        bytes.extend(b"RIFF");
        bytes.extend((36 + samples * 2).to_le_bytes());
        bytes.extend(b"WAVEfmt ");
        bytes.extend(16u32.to_le_bytes());
        bytes.extend(1u16.to_le_bytes());
        bytes.extend(1u16.to_le_bytes());
        bytes.extend(rate.to_le_bytes());
        bytes.extend((rate * 2).to_le_bytes());
        bytes.extend(2u16.to_le_bytes());
        bytes.extend(16u16.to_le_bytes());
        bytes.extend(b"data");
        bytes.extend((samples * 2).to_le_bytes());
        for i in 0..samples {
            let v = (i as f32 * pitch * std::f32::consts::TAU / rate as f32).sin();
            bytes.extend(((v * 12000.0) as i16).to_le_bytes());
        }
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    struct Fixture {
        dir: tempfile::TempDir,
        ctx: Context,
    }

    impl Fixture {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let db = Arc::new(Db::in_memory());
            let library = dir.path().join("library").to_string_lossy().into_owned();
            let settings = SettingsStore::load(db.clone(), library).unwrap().get();
            let artwork = ArtworkStore::new(dir.path().join("art")).unwrap();
            Self { ctx: Context { db, artwork, settings }, dir }
        }
        fn music(&self) -> PathBuf {
            self.dir.path().join("music")
        }
        fn run(&self, job: Job) -> Summary {
            let summary = run(&self.ctx, job, &AtomicBool::new(false), &|_| {});
            assert_eq!(summary.error, None);
            summary
        }
        fn import(&self, copy: bool, watch: bool) -> Summary {
            self.run(Job::Import { paths: vec![self.music()], copy, playlist: None, watch })
        }
        fn count(&self) -> usize {
            queries::track_ids(&self.ctx.db.lock(), &TrackSource::All, None, None, None).unwrap().ids.len()
        }
    }

    #[test]
    fn copies_without_touching_originals_and_skips_duplicates() {
        let f = Fixture::new();
        wav(&f.music().join("A - One.wav"), 1, 220.0);
        wav(&f.music().join("sub/A - Two.wav"), 1, 330.0);
        wav(&f.music().join("same again.wav"), 1, 220.0);
        fs::write(f.music().join("broken.mp3"), b"this is not audio at all").unwrap();
        fs::write(f.music().join("notes.txt"), b"ignored").unwrap();

        let first = f.import(true, false);
        assert_eq!((first.added, first.duplicate_count, first.failed_count), (2, 1, 1));
        assert!(f.music().join("A - One.wav").is_file());
        assert!(Path::new(&f.ctx.settings.library_path).join("A").is_dir());

        let again = f.import(true, false);
        assert_eq!((again.added, again.duplicate_count), (0, 3));
        assert_eq!(f.count(), 2);
    }

    #[test]
    fn rescan_finds_new_missing_and_moved_files() {
        let f = Fixture::new();
        wav(&f.music().join("one.wav"), 1, 220.0);
        wav(&f.music().join("two.wav"), 1, 330.0);
        assert_eq!(f.import(false, true).added, 2);

        wav(&f.music().join("three.wav"), 1, 440.0);
        fs::rename(f.music().join("one.wav"), f.music().join("renamed.wav")).unwrap();
        fs::remove_file(f.music().join("two.wav")).unwrap();

        let scan = f.run(Job::Rescan { requested: true });
        assert_eq!((scan.added, scan.relinked, scan.newly_missing), (1, 1, 1));
        assert_eq!(f.count(), 3);
        let missing = queries::track_ids(&f.ctx.db.lock(), &TrackSource::Missing, None, None, None).unwrap();
        assert_eq!(missing.ids.len(), 1);

        let quiet = f.run(Job::Rescan { requested: true });
        assert!(!quiet.changed_library());
        // A file that comes back is the same song as before.
        wav(&f.music().join("two.wav"), 1, 330.0);
        let back = f.run(Job::Rescan { requested: true });
        assert_eq!((back.added, back.newly_missing), (0, 0));
        assert_eq!(f.count(), 3);
        let missing = queries::track_ids(&f.ctx.db.lock(), &TrackSource::Missing, None, None, None).unwrap();
        assert!(missing.ids.is_empty());
        assert_eq!(music_folders(&f.ctx.db.lock()).unwrap()[0].track_count, 3);
    }

    #[test]
    fn names_are_safe_for_windows() {
        assert_eq!(safe_name("AC/DC: Live?", "x"), "AC_DC_ Live_");
        assert_eq!(safe_name("nul", "x"), "_nul");
        assert_eq!(safe_name("Vol. 4...", "x"), "Vol. 4");
        assert_eq!(safe_name("  ", "x"), "x");
    }
}
