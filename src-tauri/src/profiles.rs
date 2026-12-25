//! Profiles: everything Audify knows, in one file. They are saved inside
//! Audify, or exported to be kept elsewhere or brought to another PC.
//!
//! A profile is a copy of the database with the covers added to it. Sign-ins
//! are left out, as are the music files themselves.
//!
//! The database is in use while Audify runs, so an imported one is prepared
//! next to it, and takes its place at the next start.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use serde::Serialize;

use crate::db::{migrations, now_ms, Db};
use crate::error::{Error, Result};
use crate::library::artwork::ArtworkStore;
use crate::settings::{self, Settings};

pub const EXTENSION: &str = "audify";
/// "Audf". Tells profiles from other databases.
const APPLICATION: i32 = 0x4175_6466;
const LIBRARY: &str = "library.db";
const NEXT: &str = "next-library.db";
const PREVIOUS: &str = "previous-library.db";
/// How many of the profiles are kept that Audify saves by itself.
const KEEP: usize = 5;

/// What a profile file says about itself.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub path: PathBuf,
    pub name: String,
    pub saved_at: i64,
    pub songs: i64,
    pub playlists: i64,
    pub liked: i64,
    pub size: u64,
    /// Saved by Audify before another one was imported.
    pub automatic: bool,
}

/// Where profiles go that are saved inside Audify.
pub fn folder(data: &Path) -> PathBuf {
    data.join("profiles")
}

/// Writes everything to a file. Nothing is left behind if it fails.
pub fn save(
    data: &Path,
    artwork: &ArtworkStore,
    target: &Path,
    name: &str,
    automatic: bool,
) -> Result<Profile> {
    if let Some(folder) = target.parent() {
        fs::create_dir_all(folder)?;
    }
    let part = target.with_extension(format!("{}.part", rand::random::<u32>()));
    let written = write(data, artwork, &part, name, automatic)
        .and_then(|()| Ok(fs::rename(&part, target)?));
    if let Err(error) = written {
        let _ = fs::remove_file(&part);
        return Err(error);
    }
    read(target)
}

fn write(
    data: &Path,
    artwork: &ArtworkStore,
    part: &Path,
    name: &str,
    automatic: bool,
) -> Result<()> {
    // A connection of its own, so Audify can go on using the library meanwhile.
    let library = Connection::open(data.join(LIBRARY))?;
    library.busy_timeout(Duration::from_secs(10))?;
    library.execute("VACUUM INTO ?", [part.to_string_lossy()])?;
    drop(library);

    let mut conn = Connection::open(part)?;
    // Overwrites what is deleted, so no trace of a sign-in stays in the file.
    conn.pragma_update(None, "secure_delete", "ON")?;
    conn.pragma_update(None, "application_id", APPLICATION)?;
    let tx = conn.transaction()?;
    tx.execute_batch(
        "DELETE FROM accounts;
         CREATE TABLE profile (name TEXT NOT NULL, saved_at INTEGER NOT NULL, automatic INTEGER NOT NULL);
         CREATE TABLE profile_covers (file TEXT PRIMARY KEY, data BLOB NOT NULL);",
    )?;
    tx.execute("INSERT INTO profile VALUES (?, ?, ?)", params![name, now_ms(), automatic])?;
    {
        let mut covers = tx.prepare("SELECT id FROM artworks")?;
        let mut add = tx.prepare("INSERT INTO profile_covers VALUES (?, ?)")?;
        for id in covers.query_map([], |r| r.get::<_, String>(0))? {
            let id = id?;
            for file in [format!("{id}.jpg"), format!("{id}_s.jpg")] {
                if let Ok(picture) = fs::read(artwork.dir().join(&file)) {
                    add.execute(params![file, picture])?;
                }
            }
        }
    }
    tx.commit()?;
    Ok(())
}

fn open(path: &Path) -> Result<Connection> {
    let no_profile = || Error::msg("This file is not an Audify profile");
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|_| no_profile())?;
    // The file may come from anywhere, so nothing in it is allowed to run.
    conn.pragma_update(None, "trusted_schema", "OFF").map_err(|_| no_profile())?;
    let application: i32 = conn
        .query_row("PRAGMA application_id", [], |r| r.get(0))
        .map_err(|_| no_profile())?;
    if application != APPLICATION {
        return Err(no_profile());
    }
    check_shape(&conn)?;
    Ok(conn)
}

/// Whether the tables, and what runs by itself in them, are those of Audify.
fn check_shape(conn: &Connection) -> Result<()> {
    let shape = |conn: &Connection| -> rusqlite::Result<HashSet<(String, String, String)>> {
        conn.prepare(
            "SELECT type, name, COALESCE(sql, '') FROM sqlite_schema
             WHERE name NOT LIKE 'sqlite\\_%' ESCAPE '\\'
               AND name NOT IN ('profile', 'profile_covers')",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect()
    };
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    let mut expected = Connection::open_in_memory()?;
    migrations::run_to(&mut expected, version)?;
    if shape(conn)? != shape(&expected)? {
        return Err(Error::msg("This profile is damaged and cannot be used"));
    }
    Ok(())
}

/// Reads what a profile contains, without changing anything.
pub fn read(path: &Path) -> Result<Profile> {
    let conn = open(path)?;
    let (name, saved_at, automatic) = conn
        .query_row("SELECT name, saved_at, automatic FROM profile", [], |r| {
            Ok((r.get::<_, String>(0)?, r.get(1)?, r.get(2)?))
        })
        .optional()?
        .ok_or_else(|| Error::msg("This profile is damaged and cannot be used"))?;
    let count = |what: &str| conn.query_row(&format!("SELECT COUNT(*) FROM {what}"), [], |r| r.get(0));
    Ok(Profile {
        name: name.chars().take(200).collect(),
        saved_at,
        automatic,
        songs: count("tracks")?,
        playlists: count("playlists")?,
        liked: count("tracks WHERE liked_at IS NOT NULL")?,
        size: fs::metadata(path)?.len(),
        path: path.to_path_buf(),
    })
}

/// The profiles saved inside Audify, newest first.
pub fn list(data: &Path) -> Vec<Profile> {
    let files = fs::read_dir(folder(data)).into_iter().flatten().flatten().map(|e| e.path());
    let mut profiles: Vec<Profile> = files
        .filter(|path| path.extension().is_some_and(|e| e == EXTENSION))
        .filter_map(|path| {
            read(&path).map_err(|e| log::warn!("{}: {e}", path.display())).ok()
        })
        .collect();
    profiles.sort_by_key(|p| std::cmp::Reverse(p.saved_at));
    profiles
}

/// Saves a profile inside Audify.
pub fn save_here(data: &Path, artwork: &ArtworkStore, name: &str, automatic: bool) -> Result<Profile> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Error::msg("Please give the profile a name"));
    }
    let file = format!("{}-{:04x}.{EXTENSION}", now_ms(), rand::random::<u16>());
    let saved = save(data, artwork, &folder(data).join(file), name, automatic)?;
    if automatic {
        for old in list(data).iter().filter(|p| p.automatic).skip(KEEP) {
            let _ = fs::remove_file(&old.path);
        }
    }
    Ok(saved)
}

/// Deletes a profile that was saved inside Audify, and no other file.
pub fn delete(data: &Path, path: &Path) -> Result<()> {
    if path.parent() != Some(&folder(data)) || path.extension().is_none_or(|e| e != EXTENSION) {
        return Err(Error::msg("Only profiles saved in Audify can be deleted here"));
    }
    Ok(fs::remove_file(path)?)
}

/// The settings in a profile, for this PC: where music is kept and played
/// stays as it is.
pub fn settings_of(path: &Path, current: &Settings) -> Result<Settings> {
    Ok(Settings {
        library_path: current.library_path.clone(),
        output_device: current.output_device.clone(),
        wrapped_seen: current.wrapped_seen,
        ..settings::read(&open(path)?)?
    })
}

/// Prepares the library of a profile to take over at the next start.
pub fn stage(data: &Path, artwork: &ArtworkStore, path: &Path, current: &Settings) -> Result<()> {
    drop(open(path)?);
    let part = data.join(format!("{NEXT}.part"));
    let _ = fs::remove_file(&part);
    let prepared = fs::copy(path, &part)
        .map_err(Error::from)
        .and_then(|_| prepare(data, artwork, &part, current))
        .and_then(|()| Ok(fs::rename(&part, data.join(NEXT))?));
    if prepared.is_err() {
        let _ = fs::remove_file(&part);
    }
    prepared
}

fn prepare(data: &Path, artwork: &ArtworkStore, part: &Path, current: &Settings) -> Result<()> {
    let mut conn = Connection::open(part)?;
    conn.pragma_update(None, "trusted_schema", "OFF")?;
    // The copy is what counts; the file itself could have changed since.
    check_shape(&conn)?;
    let health: String = conn.query_row("PRAGMA quick_check(1)", [], |r| r.get(0))?;
    if health != "ok" {
        return Err(Error::msg("This profile is damaged and cannot be used"));
    }
    {
        let mut covers = conn.prepare("SELECT file, data FROM profile_covers")?;
        let mut rows = covers.query([])?;
        while let Some(row) = rows.next()? {
            let file: String = row.get(0)?;
            let target = artwork.dir().join(&file);
            // Covers are named after their content, so one that exists is the same.
            if cover_id(&file).is_some() && !target.exists() {
                fs::write(target, row.get_ref(1)?.as_blob().map_err(rusqlite::Error::from)?)?;
            }
        }
    }
    let settings = settings::read(&conn)?;
    if !settings.library_path.is_empty() && !Path::new(&settings.library_path).is_dir() {
        // From another PC.
        conn.execute(
            "UPDATE settings SET value = ? WHERE key = 'libraryPath'",
            [serde_json::to_string(&current.library_path)?],
        )?;
    }
    conn.execute_batch(
        "DROP TABLE profile; DROP TABLE profile_covers; PRAGMA application_id = 0;",
    )?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    migrations::run(&mut conn)?;
    // This PC stays signed in where it is.
    conn.execute("ATTACH ? AS here", [data.join(LIBRARY).to_string_lossy()])?;
    conn.execute_batch(
        "DELETE FROM main.accounts;
         INSERT INTO main.accounts SELECT * FROM here.accounts;
         DETACH here;
         VACUUM;",
    )?;
    Ok(())
}

/// The id in the name of a cover, such as "<32 hex digits>_s.jpg".
fn cover_id(file: &str) -> Option<&str> {
    let id = file.strip_suffix(".jpg")?;
    let id = id.strip_suffix("_s").unwrap_or(id);
    (id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())).then_some(id)
}

/// At the start, before the library is opened: lets an imported one take over.
pub fn take_over(data: &Path) -> bool {
    let next = data.join(NEXT);
    if !next.exists() {
        return false;
    }
    let name = |base: &str, end: &str| data.join(format!("{base}{end}"));
    let mut moved: Vec<&str> = Vec::new();
    let result = (|| {
        for end in ["", "-wal", "-shm"] {
            let _ = fs::remove_file(name(PREVIOUS, end));
            if name(LIBRARY, end).exists() {
                patiently(|| fs::rename(name(LIBRARY, end), name(PREVIOUS, end)))?;
                moved.push(end);
            }
        }
        patiently(|| fs::rename(&next, name(LIBRARY, "")))
    })();
    if let Err(error) = &result {
        log::error!("the imported profile could not take over: {error}");
        for end in moved.iter().rev() {
            let _ = fs::rename(name(PREVIOUS, end), name(LIBRARY, end));
        }
        let _ = fs::remove_file(&next);
        return false;
    }
    // It is in the profile that was saved before.
    for end in moved {
        let _ = fs::remove_file(name(PREVIOUS, end));
    }
    true
}

/// The previous Audify may still be closing its files.
fn patiently(work: impl Fn() -> std::io::Result<()>) -> std::io::Result<()> {
    for _ in 0..50 {
        if work().is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    work()
}

/// Deletes the covers of the library that was replaced.
pub fn tidy_covers(db: &Db, artwork: &ArtworkStore) -> Result<()> {
    let used: HashSet<String> = db
        .lock()
        .prepare("SELECT id FROM artworks")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for entry in fs::read_dir(artwork.dir())?.flatten() {
        let file = entry.file_name().to_string_lossy().into_owned();
        if cover_id(&file).is_some_and(|id| !used.contains(id)) {
            let _ = fs::remove_file(entry.path());
        }
    }
    Ok(())
}

/// Forgets the profile that would take over at the next start.
pub fn unstage(data: &Path) {
    let _ = fs::remove_file(data.join(NEXT));
}

/// Removes everything this module stores.
pub fn erase(data: &Path) {
    let _ = fs::remove_dir_all(folder(data));
    unstage(data);
}

#[cfg(test)]
mod tests {
    use super::*;

    const COVER: &str = "0123456789abcdef0123456789abcdef";

    fn library(data: &Path, song: &str) -> ArtworkStore {
        let db = Db::open(&data.join(LIBRARY)).unwrap();
        db.lock()
            .execute_batch(&format!(
                "INSERT INTO artworks VALUES ('{COVER}', '#fff', 0);
                 INSERT INTO artists (id, name, key) VALUES (1, 'A', 'a');
                 INSERT INTO tracks (path, title, artist_id, fingerprint, added_at, liked_at)
                    VALUES ('{song}', '{song}', 1, '', 5, 6);
                 INSERT INTO playlists (name, created_at, updated_at) VALUES ('Mix', 0, 0);
                 INSERT INTO settings VALUES ('accent', '\"#123456\"'), ('libraryPath', '\"Z:/gone\"');
                 INSERT INTO accounts (service, client_id, sealed) VALUES ('spotify', '{song}-id', X'7365637265742121');"
            ))
            .unwrap();
        let artwork = ArtworkStore::new(data.join("artwork")).unwrap();
        fs::write(artwork.path(COVER), song).unwrap();
        artwork
    }

    fn one(conn: &Connection, sql: &str) -> String {
        conn.query_row(sql, [], |r| r.get(0)).unwrap()
    }

    #[test]
    fn moves_everything_but_the_sign_in() {
        let (old, new) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let artwork = library(old.path(), "old");
        let file = old.path().join("mine.audify");
        let saved = save(old.path(), &artwork, &file, "Mine", false).unwrap();
        assert_eq!((saved.name.as_str(), saved.songs, saved.playlists, saved.liked), ("Mine", 1, 1, 1));
        let bytes = fs::read(&file).unwrap();
        assert!(!bytes.windows(8).any(|w| w == b"secret!!") && !bytes.windows(6).any(|w| w == b"old-id"));

        let here = library(new.path(), "new");
        fs::remove_file(here.path(COVER)).unwrap();
        let current = Settings { library_path: "C:/here".into(), ..Settings::default() };
        assert_eq!(settings_of(&file, &current).unwrap().accent, "#123456");
        assert!(!take_over(new.path()));
        stage(new.path(), &here, &file, &current).unwrap();
        assert!(take_over(new.path()));
        assert!(!take_over(new.path()));

        let db = Db::open(&new.path().join(LIBRARY)).unwrap();
        tidy_covers(&db, &here).unwrap();
        let conn = db.lock();
        assert_eq!(one(&conn, "SELECT title FROM tracks"), "old");
        assert_eq!(one(&conn, "SELECT client_id FROM accounts"), "new-id");
        assert_eq!(one(&conn, "SELECT value FROM settings WHERE key = 'libraryPath'"), "\"C:/here\"");
        assert_eq!(fs::read(here.path(COVER)).unwrap(), b"old");
        assert!(!new.path().join(PREVIOUS).exists());
    }

    #[test]
    fn refuses_other_files() {
        let dir = tempfile::tempdir().unwrap();
        let artwork = library(dir.path(), "song");
        let text = dir.path().join("text.audify");
        fs::write(&text, "not a profile at all").unwrap();
        assert!(read(&text).is_err());
        assert!(read(&dir.path().join(LIBRARY)).is_err());

        // Something was added that would run by itself.
        let file = dir.path().join("bad.audify");
        save(dir.path(), &artwork, &file, "Bad", false).unwrap();
        Connection::open(&file)
            .unwrap()
            .execute_batch("CREATE TRIGGER extra AFTER INSERT ON tracks BEGIN DELETE FROM tracks; END;")
            .unwrap();
        assert!(read(&file).is_err());
        let current = Settings::default();
        assert!(stage(dir.path(), &artwork, &file, &current).is_err());
        assert!(!take_over(dir.path()));
    }

    #[test]
    fn keeps_the_newest_automatic_ones() {
        let dir = tempfile::tempdir().unwrap();
        let artwork = library(dir.path(), "song");
        let mine = save_here(dir.path(), &artwork, " Mine ", false).unwrap();
        for i in 0..KEEP + 2 {
            save_here(dir.path(), &artwork, &format!("Auto {i}"), true).unwrap();
            std::thread::sleep(Duration::from_millis(3));
        }
        let all = list(dir.path());
        assert_eq!(all.len(), KEEP + 1);
        assert_eq!(all[0].name, format!("Auto {}", KEEP + 1));
        assert!(delete(dir.path(), &dir.path().join(LIBRARY)).is_err());
        delete(dir.path(), &mine.path).unwrap();
        assert_eq!(list(dir.path()).len(), KEEP);
    }
}
