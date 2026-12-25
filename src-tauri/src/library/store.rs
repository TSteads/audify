//! Writes that keep tracks, artists and albums consistent with each other.

use rusqlite::{params, Connection, OptionalExtension};

use super::{fold, metadata::Metadata, UNKNOWN_ARTIST};
use crate::db::now_ms;
use crate::error::Result;

/// Everything known about a file once it has been read.
#[derive(Clone, Debug)]
pub struct FileRecord {
    pub path: String,
    pub managed: bool,
    pub fingerprint: String,
    pub file_size: i64,
    pub modified_at: i64,
    pub meta: Metadata,
    pub artwork_id: Option<String>,
}

pub fn artist_id(conn: &Connection, name: &str) -> Result<i64> {
    let name = if name.trim().is_empty() { UNKNOWN_ARTIST } else { name.trim() };
    let key = fold(name);
    if let Some(id) = conn
        .prepare_cached("SELECT id FROM artists WHERE key = ?")?
        .query_row([&key], |r| r.get(0))
        .optional()?
    {
        return Ok(id);
    }
    conn.execute("INSERT INTO artists (name, key) VALUES (?, ?)", [name, &key])?;
    Ok(conn.last_insert_rowid())
}

fn album_id(conn: &Connection, meta: &Metadata) -> Result<Option<i64>> {
    let Some(title) = meta.album.as_deref().map(str::trim).filter(|t| !t.is_empty()) else {
        return Ok(None);
    };
    let owner = meta.album_artist.as_deref().or(meta.artist.as_deref()).unwrap_or("");
    let artist = artist_id(conn, owner)?;
    let key = fold(title);
    if let Some(id) = conn
        .prepare_cached("SELECT id FROM albums WHERE key = ? AND artist_id = ?")?
        .query_row(params![key, artist], |r| r.get::<_, i64>(0))
        .optional()?
    {
        conn.execute(
            "UPDATE albums SET year = COALESCE(year, ?) WHERE id = ?",
            params![meta.year, id],
        )?;
        return Ok(Some(id));
    }
    conn.execute(
        "INSERT INTO albums (title, key, artist_id, year) VALUES (?, ?, ?, ?)",
        params![title, key, artist, meta.year],
    )?;
    Ok(Some(conn.last_insert_rowid()))
}

fn search_text(meta: &Metadata) -> String {
    let parts = [
        Some(meta.title.as_str()),
        meta.artist.as_deref(),
        meta.album.as_deref(),
        meta.album_artist.as_deref(),
        meta.genre.as_deref(),
    ];
    fold(&parts.into_iter().flatten().collect::<Vec<_>>().join(" "))
}

/// Writes the descriptive fields of a track, creating artists and albums as needed.
pub fn write_metadata(conn: &Connection, track_id: i64, meta: &Metadata) -> Result<()> {
    let artist = artist_id(conn, meta.artist.as_deref().unwrap_or(""))?;
    let album = album_id(conn, meta)?;
    conn.execute(
        "UPDATE tracks SET title = ?, artist_id = ?, album_id = ?, genre = ?, year = ?,
                track_no = ?, disc_no = ?, search_text = ? WHERE id = ?",
        params![
            meta.title,
            artist,
            album,
            meta.genre,
            meta.year,
            meta.track_no,
            meta.disc_no,
            search_text(meta),
            track_id
        ],
    )?;
    Ok(())
}

pub fn insert(conn: &Connection, record: &FileRecord) -> Result<i64> {
    let meta = &record.meta;
    let artist = artist_id(conn, meta.artist.as_deref().unwrap_or(""))?;
    conn.execute(
        "INSERT INTO tracks (path, managed, title, artist_id, duration, format, bitrate,
                sample_rate, channels, file_size, modified_at, fingerprint, artwork_id, added_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        params![
            record.path,
            record.managed,
            meta.title,
            artist,
            meta.duration,
            meta.format,
            meta.bitrate,
            meta.sample_rate,
            meta.channels,
            record.file_size,
            record.modified_at,
            record.fingerprint,
            record.artwork_id,
            now_ms(),
        ],
    )?;
    let id = conn.last_insert_rowid();
    write_metadata(conn, id, meta)?;
    Ok(id)
}

/// Refreshes a track whose file changed on disk. Details the user edited by
/// hand are kept.
pub fn refresh(conn: &Connection, track_id: i64, record: &FileRecord) -> Result<()> {
    let edited: bool =
        conn.query_row("SELECT edited FROM tracks WHERE id = ?", [track_id], |r| r.get(0))?;
    conn.execute(
        "UPDATE tracks SET path = ?, duration = ?, format = ?, bitrate = ?, sample_rate = ?,
                channels = ?, file_size = ?, modified_at = ?, fingerprint = ?, missing = 0
         WHERE id = ?",
        params![
            record.path,
            record.meta.duration,
            record.meta.format,
            record.meta.bitrate,
            record.meta.sample_rate,
            record.meta.channels,
            record.file_size,
            record.modified_at,
            record.fingerprint,
            track_id
        ],
    )?;
    if !edited {
        conn.execute(
            "UPDATE tracks SET artwork_id = ? WHERE id = ?",
            params![record.artwork_id, track_id],
        )?;
        write_metadata(conn, track_id, &record.meta)?;
    }
    conn.execute("DELETE FROM waveforms WHERE track_id = ?", [track_id])?;
    Ok(())
}

/// Points an existing track at a new file location, for files that were moved.
pub fn relink(conn: &Connection, track_id: i64, record: &FileRecord) -> Result<()> {
    conn.execute(
        "UPDATE tracks SET path = ?, managed = ?, file_size = ?, modified_at = ?,
                fingerprint = ?, missing = 0 WHERE id = ?",
        params![
            record.path,
            record.managed,
            record.file_size,
            record.modified_at,
            record.fingerprint,
            track_id
        ],
    )?;
    Ok(())
}

pub fn set_missing(conn: &Connection, track_id: i64, missing: bool) -> Result<bool> {
    Ok(conn.execute(
        "UPDATE tracks SET missing = ?1 WHERE id = ?2 AND missing <> ?1",
        params![missing, track_id],
    )? > 0)
}

/// Removes albums, artists and artwork rows nothing refers to any more.
/// Returns the ids of artwork files that can be deleted from the cache.
pub fn prune(conn: &Connection) -> Result<Vec<String>> {
    super::credits::ensure(conn)?;
    conn.execute(
        "DELETE FROM albums WHERE id NOT IN (SELECT album_id FROM tracks WHERE album_id IS NOT NULL)",
        [],
    )?;
    conn.execute(
        "DELETE FROM artists WHERE id NOT IN (SELECT artist_id FROM tracks)
            AND id NOT IN (SELECT artist_id FROM albums)
            AND id NOT IN (SELECT artist_id FROM credits)
            AND id NOT IN (SELECT artist_id FROM album_credits)",
        [],
    )?;
    let mut stmt = conn.prepare_cached(
        "DELETE FROM artworks WHERE
            id NOT IN (SELECT artwork_id FROM tracks WHERE artwork_id IS NOT NULL)
            AND id NOT IN (SELECT artwork_id FROM albums WHERE artwork_id IS NOT NULL)
            AND id NOT IN (SELECT artwork_id FROM playlists WHERE artwork_id IS NOT NULL)
            AND created_at < ? RETURNING id",
    )?;
    // Recent artwork may belong to an import that has not inserted its tracks yet.
    let rows = stmt.query_map([now_ms() - 60 * 60 * 1000], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}
