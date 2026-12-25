//! Reading and writing imports, online songs, and the gaps in playlists that
//! wait for them.

use std::collections::{HashMap, HashSet};

use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};

use super::matching::{Level, Library};
use crate::db::now_ms;
use crate::error::{Error, Result};
use crate::library::fold;

/// Older finished imports are dropped from the history.
const HISTORY: i64 = 60;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Destination {
    None,
    Existing { id: i64 },
    New { name: String },
}

/// The user's choices for an import, kept so it can be repeated for the rest.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Options {
    pub copy: bool,
    pub skip_duplicates: bool,
    /// Keep checking the chosen folders for new songs.
    pub watch: bool,
    pub playlist: Destination,
    /// The user confirmed they may download these files.
    pub rights: bool,
    /// The files and folders the user picked.
    pub roots: Vec<String>,
    /// Where this import starts within the playlist it goes to.
    pub first_index: Option<i64>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            copy: true,
            skip_duplicates: true,
            watch: false,
            playlist: Destination::None,
            rights: false,
            roots: vec![],
            first_index: None,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Batch {
    pub id: i64,
    /// "files", "folder", "scan", "url", "spotify" or "soundcloud".
    pub source: String,
    pub name: String,
    pub url: Option<String>,
    pub artwork_url: Option<String>,
    pub origin: Option<String>,
    /// "reading", "review", "running" or "done".
    pub state: String,
    pub error: Option<String>,
    pub options: Options,
    pub playlist_id: Option<i64>,
    /// A playlist made earlier from the same list.
    pub earlier_playlist_id: Option<i64>,
    pub created_at: i64,
    /// Number of items by status.
    pub counts: HashMap<String, i64>,
    pub total: i64,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: i64,
    pub batch_id: i64,
    pub position: i64,
    /// "file", "download", "link" or "artist".
    pub kind: String,
    /// "ready", "working", "added", "matched", "linked", "duplicate", "failed".
    pub status: String,
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub duration: Option<f64>,
    pub artwork_id: Option<String>,
    pub artwork_url: Option<String>,
    pub service: Option<String>,
    pub service_id: Option<String>,
    pub url: Option<String>,
    pub path: Option<String>,
    pub offered: bool,
    pub note: Option<String>,
    pub match_id: Option<i64>,
    /// "exists" for files, "good", "check" or "chosen" for online songs.
    pub match_level: Option<String>,
    pub track_id: Option<i64>,
    /// Only while downloading, from 0 to 1.
    pub progress: Option<f64>,
}

const ITEM: &str = "SELECT id, batch_id, position, kind, status, title, artist, album, duration,
    artwork_id, artwork_url, service, service_id, url, path, offered, note, match_id, match_level,
    track_id FROM import_items";

fn item(r: &Row) -> rusqlite::Result<Item> {
    Ok(Item {
        id: r.get(0)?,
        batch_id: r.get(1)?,
        position: r.get(2)?,
        kind: r.get(3)?,
        status: r.get(4)?,
        title: r.get(5)?,
        artist: r.get(6)?,
        album: r.get(7)?,
        duration: r.get(8)?,
        artwork_id: r.get(9)?,
        artwork_url: r.get(10)?,
        service: r.get(11)?,
        service_id: r.get(12)?,
        url: r.get(13)?,
        path: r.get(14)?,
        offered: r.get(15)?,
        note: r.get(16)?,
        match_id: r.get(17)?,
        match_level: r.get(18)?,
        track_id: r.get(19)?,
        progress: None,
    })
}

pub struct NewBatch<'a> {
    pub source: &'a str,
    pub name: &'a str,
    pub url: Option<&'a str>,
    pub artwork_url: Option<&'a str>,
    pub origin: Option<&'a str>,
    pub state: &'a str,
    pub options: Options,
}

pub fn create_batch(conn: &Connection, new: &NewBatch) -> Result<i64> {
    conn.execute(
        "INSERT INTO import_batches (source, name, url, artwork_url, origin, state, options, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        params![
            new.source,
            new.name,
            new.url,
            new.artwork_url,
            new.origin,
            new.state,
            serde_json::to_string(&new.options)?,
            now_ms()
        ],
    )?;
    let id = conn.last_insert_rowid();
    conn.execute(
        "DELETE FROM import_batches WHERE state = 'done' AND id NOT IN
            (SELECT id FROM import_batches ORDER BY id DESC LIMIT ?)",
        [HISTORY],
    )?;
    Ok(id)
}

pub fn batches(conn: &Connection) -> Result<Vec<Batch>> {
    let mut stmt = conn.prepare_cached("SELECT id FROM import_batches ORDER BY id DESC")?;
    let ids = stmt.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<Vec<i64>>>()?;
    ids.into_iter().map(|id| batch(conn, id)).collect()
}

pub fn batch(conn: &Connection, id: i64) -> Result<Batch> {
    let mut batch = conn
        .prepare_cached(
            "SELECT id, source, name, url, artwork_url, origin, state, error, options, playlist_id,
                    created_at,
                    (SELECT MAX(p.id) FROM playlists p WHERE p.origin = b.origin)
             FROM import_batches b WHERE id = ?",
        )?
        .query_row([id], |r| {
            Ok(Batch {
                id: r.get(0)?,
                source: r.get(1)?,
                name: r.get(2)?,
                url: r.get(3)?,
                artwork_url: r.get(4)?,
                origin: r.get(5)?,
                state: r.get(6)?,
                error: r.get(7)?,
                options: serde_json::from_str(&r.get::<_, String>(8)?).unwrap_or_default(),
                playlist_id: r.get(9)?,
                created_at: r.get(10)?,
                earlier_playlist_id: r.get(11)?,
                counts: HashMap::new(),
                total: 0,
            })
        })
        .optional()?
        .ok_or_else(|| Error::msg("That import no longer exists"))?;
    let mut stmt = conn.prepare_cached(
        "SELECT status, COUNT(*) FROM import_items WHERE batch_id = ? GROUP BY status",
    )?;
    for row in stmt.query_map([id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
        let (status, count) = row?;
        batch.total += count;
        batch.counts.insert(status, count);
    }
    Ok(batch)
}

pub fn items(conn: &Connection, batch: i64) -> Result<Vec<Item>> {
    let mut stmt = conn.prepare_cached(&format!("{ITEM} WHERE batch_id = ? ORDER BY position"))?;
    let rows = stmt.query_map([batch], item)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn get_item(conn: &Connection, id: i64) -> Result<Item> {
    conn.prepare_cached(&format!("{ITEM} WHERE id = ?"))?
        .query_row([id], item)
        .optional()?
        .ok_or_else(|| Error::msg("That import no longer exists"))
}

/// Adds an item and fills in its id.
pub fn add_item(conn: &Connection, new: &mut Item) -> Result<()> {
    conn.prepare_cached(
        "INSERT INTO import_items (batch_id, position, kind, status, title, artist, album, duration,
            artwork_id, artwork_url, service, service_id, url, path, offered, note, match_id,
            match_level, track_id)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )?
    .execute(params![
        new.batch_id,
        new.position,
        new.kind,
        new.status,
        new.title,
        new.artist,
        new.album,
        new.duration,
        new.artwork_id,
        new.artwork_url,
        new.service,
        new.service_id,
        new.url,
        new.path,
        new.offered,
        new.note,
        new.match_id,
        new.match_level,
        new.track_id
    ])?;
    new.id = conn.last_insert_rowid();
    Ok(())
}

pub fn set_status(conn: &Connection, item: &Item) -> Result<()> {
    conn.prepare_cached("UPDATE import_items SET status = ?, note = ?, track_id = ? WHERE id = ?")?
        .execute(params![item.status, item.note, item.track_id, item.id])?;
    Ok(())
}

pub fn set_state(conn: &Connection, batch: i64, state: &str, error: Option<&str>) -> Result<()> {
    conn.execute(
        "UPDATE import_batches SET state = ?, error = ? WHERE id = ?",
        params![state, error, batch],
    )?;
    Ok(())
}

pub fn set_options(conn: &Connection, batch: i64, options: &Options) -> Result<()> {
    conn.execute(
        "UPDATE import_batches SET options = ? WHERE id = ?",
        params![serde_json::to_string(options)?, batch],
    )?;
    Ok(())
}

pub fn set_match(conn: &Connection, id: i64, track: Option<i64>) -> Result<Item> {
    conn.execute(
        "UPDATE import_items SET match_id = ?, match_level = ? WHERE id = ?",
        params![track, track.map(|_| "chosen"), id],
    )?;
    get_item(conn, id)
}

/// Confirms every match the user was asked to check.
pub fn accept_matches(conn: &Connection, batch: i64) -> Result<()> {
    conn.execute(
        "UPDATE import_items SET match_level = 'chosen'
         WHERE batch_id = ? AND match_level = 'check' AND match_id IS NOT NULL",
        [batch],
    )?;
    Ok(())
}

/// Imports cut off by closing the app can be started again.
pub fn recover(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "UPDATE import_items SET status = 'ready', note = NULL WHERE status = 'working';
         UPDATE import_batches SET state = 'review', error = 'Audify was closed before this import was finished'
          WHERE state IN ('reading', 'running');",
    )?;
    Ok(())
}

// ---- Online songs ---------------------------------------------------------

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OnlineSong {
    pub id: i64,
    pub service: String,
    pub url: String,
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub duration: Option<f64>,
    pub artwork_url: Option<String>,
    pub offered: bool,
    pub track_id: Option<i64>,
    pub added_at: i64,
    /// Its place in the playlist that was asked for, counted from 1.
    pub place: Option<i64>,
}

const SONG: &str = "s.id, s.service, s.url, s.title, s.artist, s.album, s.duration, s.artwork_url,
    s.offered, s.track_id, s.added_at";

fn online_song(r: &Row) -> rusqlite::Result<OnlineSong> {
    Ok(OnlineSong {
        id: r.get(0)?,
        service: r.get(1)?,
        url: r.get(2)?,
        title: r.get(3)?,
        artist: r.get(4)?,
        album: r.get(5)?,
        duration: r.get(6)?,
        artwork_url: r.get(7)?,
        offered: r.get(8)?,
        track_id: r.get(9)?,
        added_at: r.get(10)?,
        place: r.get(11)?,
    })
}

/// The songs a playlist is waiting for, or everything that was saved.
pub fn online_songs(conn: &Connection, playlist: Option<i64>) -> Result<Vec<OnlineSong>> {
    let rows = match playlist {
        Some(playlist) => conn
            .prepare_cached(&format!(
                "SELECT {SONG}, g.source_index + 1 FROM playlist_gaps g
                 JOIN online_songs s ON s.id = g.song_id
                 WHERE g.playlist_id = ? ORDER BY g.source_index"
            ))?
            .query_map([playlist], online_song)?
            .collect::<rusqlite::Result<Vec<_>>>()?,
        None => conn
            .prepare_cached(&format!(
                "SELECT {SONG}, NULL FROM online_songs s ORDER BY s.added_at DESC, s.id"
            ))?
            .query_map([], online_song)?
            .collect::<rusqlite::Result<Vec<_>>>()?,
    };
    Ok(rows)
}

pub fn save_online_song(conn: &Connection, item: &Item, track: Option<i64>) -> Result<i64> {
    let service = item.service.as_deref().unwrap_or("web");
    let service_id = item.service_id.as_deref().unwrap_or("");
    conn.prepare_cached(
        "INSERT INTO online_songs (service, service_id, url, title, artist, album, duration,
                artwork_url, offered, track_id, added_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (service, service_id) DO UPDATE SET url = excluded.url, title = excluded.title,
            artist = COALESCE(excluded.artist, artist), album = COALESCE(excluded.album, album),
            duration = COALESCE(excluded.duration, duration), artwork_url = excluded.artwork_url,
            offered = excluded.offered, track_id = COALESCE(excluded.track_id, track_id)",
    )?
    .execute(params![
        service,
        service_id,
        item.url.as_deref().unwrap_or(""),
        item.title,
        item.artist,
        item.album,
        item.duration,
        item.artwork_url,
        item.offered,
        track,
        now_ms()
    ])?;
    Ok(conn.query_row(
        "SELECT id FROM online_songs WHERE service = ? AND service_id = ?",
        [service, service_id],
        |r| r.get(0),
    )?)
}

/// The song in the library an online song was linked with before.
pub fn settled_match(conn: &Connection, item: &Item) -> Result<Option<i64>> {
    Ok(conn
        .prepare_cached(
            "SELECT track_id FROM online_songs
             WHERE service = ? AND service_id = ? AND track_id IS NOT NULL",
        )?
        .query_row(params![item.service, item.service_id], |r| r.get(0))
        .optional()?)
}

pub fn remove_online_songs(conn: &mut Connection, ids: &[i64]) -> Result<()> {
    let tx = conn.transaction()?;
    for id in ids {
        tx.execute("DELETE FROM online_songs WHERE id = ?", [id])?;
    }
    tx.commit()?;
    Ok(())
}

pub fn remove_gap(conn: &Connection, playlist: i64, song: i64) -> Result<()> {
    conn.execute("DELETE FROM playlist_gaps WHERE playlist_id = ? AND song_id = ?", [playlist, song])?;
    Ok(())
}

/// Says that an online song is this song in the library, and puts it into the
/// playlists that were waiting for it.
pub fn link_song(conn: &mut Connection, song: i64, track: i64) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute("UPDATE online_songs SET track_id = ? WHERE id = ?", [track, song])?;
    let gaps: Vec<(i64, i64)> = tx
        .prepare_cached("DELETE FROM playlist_gaps WHERE song_id = ? RETURNING playlist_id, source_index")?
        .query_map([song], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (playlist, index) in gaps {
        place(&tx, playlist, &[(index, track)])?;
    }
    tx.commit()?;
    Ok(())
}

/// Looks for saved online songs that have since been added to the library.
/// Only certain matches count. Returns how many were found.
pub fn match_saved(conn: &mut Connection) -> Result<usize> {
    let open: Vec<_> = online_songs(conn, None)?.into_iter().filter(|s| s.track_id.is_none()).collect();
    if open.is_empty() {
        return Ok(0);
    }
    let library = Library::load(conn)?;
    let mut found = 0;
    for song in open {
        if let Some((track, Level::Good)) =
            library.find(&song.title, song.artist.as_deref(), song.duration)
        {
            link_song(conn, song.id, track)?;
            found += 1;
        }
    }
    Ok(found)
}

// ---- Playlists ------------------------------------------------------------

/// Inserts songs by their place in the original list. Entries the user added or
/// moved keep their place.
fn place(conn: &Connection, playlist: i64, songs: &[(i64, i64)]) -> Result<()> {
    let mut order: Vec<(i64, Option<i64>)> = conn
        .prepare_cached(
            "SELECT id, source_index FROM playlist_tracks WHERE playlist_id = ? ORDER BY position",
        )?
        .query_map([playlist], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let now = now_ms();
    for (index, track) in songs {
        conn.prepare_cached(
            "INSERT INTO playlist_tracks (playlist_id, track_id, position, added_at, source_index)
             VALUES (?, ?, 0, ?, ?)",
        )?
        .execute(params![playlist, track, now, index])?;
        let entry = (conn.last_insert_rowid(), Some(*index));
        let after = order.iter().rposition(|(_, i)| i.is_some_and(|i| i < *index)).map(|p| p + 1);
        let before = || order.iter().position(|(_, i)| i.is_some_and(|i| i > *index));
        let target = after.or_else(before).unwrap_or(order.len());
        order.insert(target, entry);
    }
    let mut stmt = conn.prepare_cached("UPDATE playlist_tracks SET position = ? WHERE id = ?")?;
    for (position, (id, _)) in order.iter().enumerate() {
        stmt.execute([position as i64, *id])?;
    }
    conn.execute("UPDATE playlists SET updated_at = ? WHERE id = ?", [now, playlist])?;
    Ok(())
}

/// Puts everything that was imported so far into the chosen playlist, and
/// leaves gaps for songs that are only known by a link.
pub fn fill_playlist(conn: &mut Connection, batch_id: i64) -> Result<()> {
    let batch = batch(conn, batch_id)?;
    let mut options = batch.options.clone();
    let tx = conn.transaction()?;
    let waiting: Vec<Item> = tx
        .prepare_cached(&format!(
            "{ITEM} WHERE batch_id = ? AND placed = 0 AND kind <> 'artist'
                AND status IN ('added', 'matched', 'linked', 'duplicate') ORDER BY position"
        ))?
        .query_map([batch_id], item)?
        .collect::<rusqlite::Result<_>>()?;
    if waiting.is_empty() || options.playlist == Destination::None {
        return Ok(());
    }

    let first_time = options.first_index.is_none();
    let playlist = match &options.playlist {
        Destination::None => return Ok(()),
        Destination::Existing { id } => *id,
        Destination::New { name } => {
            let id = crate::playlists::create_playlist(&tx, name, None)?;
            tx.execute("UPDATE playlists SET origin = ? WHERE id = ?", params![batch.origin, id])?;
            options.first_index = Some(0);
            id
        }
    };
    let exists: bool =
        tx.query_row("SELECT EXISTS(SELECT 1 FROM playlists WHERE id = ?)", [playlist], |r| r.get(0))?;
    if !exists {
        return Err(Error::msg("The chosen playlist no longer exists"));
    }
    // Adding to a playlist with songs in it: what is there already is skipped.
    let mut present: HashSet<i64> = HashSet::new();
    if first_time && options.first_index.is_none() {
        present = tx
            .prepare_cached("SELECT track_id FROM playlist_tracks WHERE playlist_id = ?")?
            .query_map([playlist], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        options.first_index = Some(tx.query_row(
            "SELECT 1 + MAX(
                (SELECT COALESCE(MAX(source_index), -1) FROM playlist_tracks WHERE playlist_id = ?1),
                (SELECT COALESCE(MAX(source_index), -1) FROM playlist_gaps WHERE playlist_id = ?1),
                (SELECT COUNT(*) - 1 FROM playlist_tracks WHERE playlist_id = ?1))",
            [playlist],
            |r| r.get(0),
        )?);
        // Entries from before belong in front of the new ones.
        tx.execute(
            "UPDATE playlist_tracks SET source_index = position
             WHERE playlist_id = ? AND source_index IS NULL AND NOT EXISTS
                (SELECT 1 FROM playlist_tracks WHERE playlist_id = ?1 AND source_index IS NOT NULL)",
            [playlist],
        )?;
    }
    let first = options.first_index.unwrap_or(0);

    let mut songs = Vec::new();
    for item in &waiting {
        let index = first + item.position;
        match item.track_id {
            Some(track) if !present.contains(&track) => songs.push((index, track)),
            Some(_) => {}
            None if item.status == "linked" => {
                let song = save_online_song(&tx, item, None)?;
                let known: bool = tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM playlist_gaps WHERE playlist_id = ? AND song_id = ?)",
                    [playlist, song],
                    |r| r.get(0),
                )?;
                if !known {
                    tx.execute(
                        "INSERT INTO playlist_gaps (playlist_id, song_id, source_index) VALUES (?, ?, ?)",
                        [playlist, song, index],
                    )?;
                }
            }
            // The song was removed from the library in the meantime.
            None => {}
        }
        tx.prepare_cached("UPDATE import_items SET placed = 1 WHERE id = ?")?.execute([item.id])?;
    }
    place(&tx, playlist, &songs)?;
    options.playlist = Destination::Existing { id: playlist };
    set_options(&tx, batch_id, &options)?;
    tx.execute("UPDATE import_batches SET playlist_id = ? WHERE id = ?", [playlist, batch_id])?;
    tx.commit()?;
    Ok(())
}

// ---- Online artists -------------------------------------------------------

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OnlineArtist {
    pub id: i64,
    pub service: String,
    pub url: String,
    pub name: String,
    pub artwork_url: Option<String>,
    /// The same artist in the library.
    pub artist_id: Option<i64>,
}

pub fn library_artist(conn: &Connection, name: &str) -> Result<Option<i64>> {
    Ok(conn
        .prepare_cached("SELECT id FROM artists WHERE key = ?")?
        .query_row([fold(name)], |r| r.get(0))
        .optional()?)
}

pub fn online_artists(conn: &Connection) -> Result<Vec<OnlineArtist>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, service, url, name, artwork_url FROM online_artists ORDER BY name COLLATE NOCASE",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(OnlineArtist {
            id: r.get(0)?,
            service: r.get(1)?,
            url: r.get(2)?,
            name: r.get(3)?,
            artwork_url: r.get(4)?,
            artist_id: None,
        })
    })?;
    let mut artists = rows.collect::<rusqlite::Result<Vec<_>>>()?;
    for artist in &mut artists {
        artist.artist_id = library_artist(conn, &artist.name)?;
    }
    Ok(artists)
}

pub fn save_online_artist(conn: &Connection, item: &Item) -> Result<()> {
    conn.execute(
        "INSERT INTO online_artists (service, service_id, url, name, artwork_url, added_at)
         VALUES (?, ?, ?, ?, ?, ?)
         ON CONFLICT (service, service_id) DO UPDATE SET url = excluded.url, name = excluded.name,
            artwork_url = excluded.artwork_url",
        params![item.service, item.service_id, item.url, item.title, item.artwork_url, now_ms()],
    )?;
    Ok(())
}

pub fn remove_online_artist(conn: &Connection, id: i64) -> Result<()> {
    conn.execute("DELETE FROM online_artists WHERE id = ?", [id])?;
    Ok(())
}

/// Deletes everything that came from an account. Music files and playlists
/// stay; playlists only lose the entries that were nothing but links.
pub fn forget_service(conn: &mut Connection, service: &str) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM online_songs WHERE service = ?", [service])?;
    tx.execute("DELETE FROM online_artists WHERE service = ?", [service])?;
    tx.execute("DELETE FROM import_batches WHERE source = ?", [service])?;
    tx.execute("DELETE FROM import_items WHERE service = ?", [service])?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    fn add_track(conn: &Connection, id: i64, title: &str) {
        conn.execute("INSERT OR IGNORE INTO artists (id, name, key) VALUES (1, 'Low Tide', 'low tide')", [])
            .unwrap();
        conn.execute(
            "INSERT INTO tracks (id, path, title, artist_id, duration, fingerprint, added_at)
             VALUES (?1, ?1, ?2, 1, 200, '', 0)",
            params![id, title],
        )
        .unwrap();
    }

    fn titles(conn: &Connection, playlist: i64) -> Vec<String> {
        conn.prepare(
            "SELECT t.title FROM playlist_tracks p JOIN tracks t ON t.id = p.track_id
             WHERE p.playlist_id = ? ORDER BY p.position",
        )
        .unwrap()
        .query_map([playlist], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
    }

    fn import(conn: &mut Connection, playlist: Destination, songs: &[(&str, Option<i64>)]) -> i64 {
        let id = create_batch(
            conn,
            &NewBatch {
                source: "spotify",
                name: "Mix",
                url: None,
                artwork_url: None,
                origin: Some("spotify:playlist:1"),
                state: "done",
                options: Options { playlist, ..Default::default() },
            },
        )
        .unwrap();
        for (i, (title, track)) in songs.iter().enumerate() {
            let mut item = Item {
                batch_id: id,
                position: i as i64,
                kind: "link".into(),
                status: if track.is_some() { "matched" } else { "linked" }.into(),
                title: title.to_string(),
                artist: Some("Low Tide".into()),
                duration: Some(200.0),
                service: Some("spotify".into()),
                service_id: Some(title.to_string()),
                track_id: *track,
                ..Default::default()
            };
            add_item(conn, &mut item).unwrap();
        }
        fill_playlist(conn, id).unwrap();
        batch(conn, id).unwrap().playlist_id.unwrap()
    }

    #[test]
    fn gaps_are_filled_at_the_original_place() {
        let db = Db::in_memory();
        let mut conn = db.lock();
        add_track(&conn, 1, "One");
        add_track(&conn, 3, "Three");
        let songs = [("One", Some(1)), ("Two", None), ("Three", Some(3)), ("Four", None)];
        let playlist = import(&mut conn, Destination::New { name: "Mix".into() }, &songs);
        assert_eq!(titles(&conn, playlist), ["One", "Three"]);
        let open = online_songs(&conn, Some(playlist)).unwrap();
        assert_eq!(open.iter().map(|s| s.place).collect::<Vec<_>>(), [Some(2), Some(4)]);

        assert_eq!(match_saved(&mut conn).unwrap(), 0);
        add_track(&conn, 2, "Two");
        add_track(&conn, 4, "Four");
        assert_eq!(match_saved(&mut conn).unwrap(), 2);
        assert_eq!(titles(&conn, playlist), ["One", "Two", "Three", "Four"]);
        assert!(online_songs(&conn, Some(playlist)).unwrap().is_empty());
    }

    #[test]
    fn adding_to_a_playlist_keeps_what_is_there() {
        let db = Db::in_memory();
        let mut conn = db.lock();
        for (id, title) in [(1, "One"), (2, "Two"), (3, "Three")] {
            add_track(&conn, id, title);
        }
        let playlist = crate::playlists::create_playlist(&conn, "Mine", None).unwrap();
        crate::playlists::add_tracks(&mut conn, playlist, &[3, 1]).unwrap();
        let songs = [("One", Some(1)), ("Gap", None), ("Two", Some(2)), ("Two", Some(2))];
        import(&mut conn, Destination::Existing { id: playlist }, &songs);
        // "One" was there; the double "Two" is part of the original list.
        assert_eq!(titles(&conn, playlist), ["Three", "One", "Two", "Two"]);
        add_track(&conn, 9, "Gap");
        assert_eq!(match_saved(&mut conn).unwrap(), 1);
        assert_eq!(titles(&conn, playlist), ["Three", "One", "Gap", "Two", "Two"]);

        forget_service(&mut conn, "spotify").unwrap();
        assert!(batches(&conn).unwrap().is_empty());
        assert_eq!(titles(&conn, playlist).len(), 5);
    }
}
