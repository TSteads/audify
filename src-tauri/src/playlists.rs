//! Playlists and the folders that organise them.

use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};

use crate::db::now_ms;
use crate::error::{Error, Result};
use crate::library::queries;
use crate::online::Service;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Playlist {
    pub id: i64,
    pub name: String,
    pub description: String,
    /// Artwork chosen by the user. Without it, `covers` makes up a mosaic.
    pub artwork: Option<String>,
    pub color: Option<String>,
    pub covers: Vec<String>,
    pub folder_id: Option<i64>,
    pub position: i64,
    pub track_count: i64,
    pub duration: f64,
    pub created_at: i64,
    pub updated_at: i64,
    /// The music service it was imported from.
    pub service: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Folder {
    pub id: i64,
    pub name: String,
    pub parent_id: Option<i64>,
    pub position: i64,
    pub expanded: bool,
}

#[derive(Debug, Serialize)]
pub struct Organisation {
    pub playlists: Vec<Playlist>,
    pub folders: Vec<Folder>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ItemKind {
    Playlist,
    Folder,
}

/// Origins look like "spotify:playlist:37i9dQ".
fn service_of(origin: &str) -> Option<String> {
    let key = origin.split(':').next()?;
    Service::ALL.iter().any(|s| s.key() == key).then(|| key.to_string())
}

pub fn organisation(conn: &Connection) -> Result<Organisation> {
    let mut stmt = conn.prepare_cached(
        "SELECT p.id, p.name, p.description, p.artwork_id, p.folder_id, p.position,
                (SELECT COUNT(*) FROM playlist_tracks WHERE playlist_id = p.id),
                (SELECT COALESCE(SUM(t.duration), 0.0) FROM playlist_tracks pt
                   JOIN tracks t ON t.id = pt.track_id WHERE pt.playlist_id = p.id),
                p.created_at, p.updated_at, aw.color, p.origin
         FROM playlists p LEFT JOIN artworks aw ON aw.id = p.artwork_id
         ORDER BY p.position, p.id",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(Playlist {
            id: r.get(0)?,
            name: r.get(1)?,
            description: r.get(2)?,
            artwork: r.get(3)?,
            covers: vec![],
            folder_id: r.get(4)?,
            position: r.get(5)?,
            track_count: r.get(6)?,
            duration: r.get(7)?,
            created_at: r.get(8)?,
            updated_at: r.get(9)?,
            color: r.get(10)?,
            service: r.get::<_, Option<String>>(11)?.and_then(|origin| service_of(&origin)),
        })
    })?;
    let mut playlists = rows.collect::<rusqlite::Result<Vec<_>>>()?;
    for playlist in &mut playlists {
        if playlist.artwork.is_none() {
            playlist.covers = queries::playlist_covers(conn, playlist.id)?;
            if let Some(first) = playlist.covers.first() {
                playlist.color = conn
                    .query_row("SELECT color FROM artworks WHERE id = ?", [first], |r| r.get(0))
                    .optional()?;
            }
        }
    }

    let mut stmt = conn.prepare_cached(
        "SELECT id, name, parent_id, position, expanded FROM folders ORDER BY position, id",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(Folder {
            id: r.get(0)?,
            name: r.get(1)?,
            parent_id: r.get(2)?,
            position: r.get(3)?,
            expanded: r.get(4)?,
        })
    })?;
    let folders = rows.collect::<rusqlite::Result<_>>()?;
    Ok(Organisation { playlists, folders })
}

fn valid_name(name: &str) -> Result<&str> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Error::msg("Please enter a name"));
    }
    Ok(name)
}

/// Playlists and folders share one order within their parent folder.
fn next_position(conn: &Connection, parent: Option<i64>) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COALESCE(MAX(position), -1) + 1 FROM (
            SELECT position FROM playlists WHERE folder_id IS ?1
            UNION ALL SELECT position FROM folders WHERE parent_id IS ?1)",
        [parent],
        |r| r.get(0),
    )?)
}

pub fn create_playlist(conn: &Connection, name: &str, folder: Option<i64>) -> Result<i64> {
    let now = now_ms();
    conn.execute(
        "INSERT INTO playlists (name, folder_id, position, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?)",
        params![valid_name(name)?, folder, next_position(conn, folder)?, now, now],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn update_playlist(
    conn: &Connection,
    id: i64,
    name: Option<&str>,
    description: Option<&str>,
) -> Result<()> {
    if let Some(name) = name {
        conn.execute("UPDATE playlists SET name = ? WHERE id = ?", params![valid_name(name)?, id])?;
    }
    if let Some(description) = description {
        conn.execute(
            "UPDATE playlists SET description = ? WHERE id = ?",
            params![description.trim(), id],
        )?;
    }
    touch(conn, id)
}

pub fn set_playlist_artwork(conn: &Connection, id: i64, artwork: Option<&str>) -> Result<()> {
    conn.execute("UPDATE playlists SET artwork_id = ? WHERE id = ?", params![artwork, id])?;
    touch(conn, id)
}

pub fn delete_playlist(conn: &Connection, id: i64) -> Result<()> {
    conn.execute("DELETE FROM playlists WHERE id = ?", [id])?;
    Ok(())
}

fn touch(conn: &Connection, id: i64) -> Result<()> {
    conn.execute("UPDATE playlists SET updated_at = ? WHERE id = ?", params![now_ms(), id])?;
    Ok(())
}

pub fn add_tracks(conn: &mut Connection, playlist: i64, tracks: &[i64]) -> Result<()> {
    let tx = conn.transaction()?;
    let exists: bool =
        tx.query_row("SELECT EXISTS(SELECT 1 FROM playlists WHERE id = ?)", [playlist], |r| r.get(0))?;
    if !exists {
        return Err(Error::msg("That playlist no longer exists"));
    }
    let start: i64 = tx.query_row(
        "SELECT COALESCE(MAX(position), -1) + 1 FROM playlist_tracks WHERE playlist_id = ?",
        [playlist],
        |r| r.get(0),
    )?;
    let now = now_ms();
    for (offset, track) in tracks.iter().enumerate() {
        tx.prepare_cached(
            "INSERT INTO playlist_tracks (playlist_id, track_id, position, added_at)
             VALUES (?, ?, ?, ?)",
        )?
        .execute(params![playlist, track, start + offset as i64, now])?;
    }
    touch(&tx, playlist)?;
    tx.commit()?;
    Ok(())
}

/// Which of these songs are already in the playlist.
pub fn already_in(conn: &Connection, playlist: i64, tracks: &[i64]) -> Result<Vec<i64>> {
    let mut stmt = conn.prepare_cached(
        "SELECT EXISTS(SELECT 1 FROM playlist_tracks WHERE playlist_id = ? AND track_id = ?)",
    )?;
    let mut found = Vec::new();
    for track in tracks {
        if stmt.query_row([playlist, *track], |r| r.get(0))? {
            found.push(*track);
        }
    }
    Ok(found)
}

pub fn remove_entries(conn: &mut Connection, playlist: i64, entries: &[i64]) -> Result<()> {
    let tx = conn.transaction()?;
    for entry in entries {
        tx.execute(
            "DELETE FROM playlist_tracks WHERE id = ? AND playlist_id = ?",
            [*entry, playlist],
        )?;
    }
    touch(&tx, playlist)?;
    tx.commit()?;
    Ok(())
}

fn entry_order(conn: &Connection, playlist: i64) -> Result<Vec<i64>> {
    let mut stmt = conn
        .prepare_cached("SELECT id FROM playlist_tracks WHERE playlist_id = ? ORDER BY position")?;
    let rows = stmt.query_map([playlist], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn write_entry_order(tx: &Transaction, playlist: i64, order: &[i64]) -> Result<()> {
    let mut stmt = tx.prepare_cached("UPDATE playlist_tracks SET position = ? WHERE id = ?")?;
    for (position, id) in order.iter().enumerate() {
        stmt.execute([position as i64, *id])?;
    }
    drop(stmt);
    touch(tx, playlist)
}

/// Moves entries so they sit in front of `before`, or at the end.
pub fn move_entries(
    conn: &mut Connection,
    playlist: i64,
    entries: &[i64],
    before: Option<i64>,
) -> Result<()> {
    let tx = conn.transaction()?;
    let order = reorder(entry_order(&tx, playlist)?, entries, before);
    write_entry_order(&tx, playlist, &order)?;
    tx.commit()?;
    Ok(())
}

/// Permanently rearranges a playlist, e.g. after sorting it by artist.
pub fn set_entry_order(conn: &mut Connection, playlist: i64, order: &[i64]) -> Result<()> {
    let tx = conn.transaction()?;
    let mut current = entry_order(&tx, playlist)?;
    let mut wanted = order.to_vec();
    wanted.sort_unstable();
    current.sort_unstable();
    if wanted != current {
        return Err(Error::msg("The playlist changed in the meantime. Please try again."));
    }
    write_entry_order(&tx, playlist, order)?;
    tx.commit()?;
    Ok(())
}

pub fn reorder<T: PartialEq + Copy>(order: Vec<T>, moving: &[T], before: Option<T>) -> Vec<T> {
    // Dropping a selection onto itself should land after its unmoved neighbours.
    let target = before.and_then(|b| {
        let start = order.iter().position(|x| *x == b)?;
        order[start..].iter().find(|x| !moving.contains(x)).copied()
    });
    let moved: Vec<T> = order.iter().filter(|x| moving.contains(x)).copied().collect();
    let mut rest: Vec<T> = order.into_iter().filter(|x| !moving.contains(x)).collect();
    let index = target.and_then(|t| rest.iter().position(|x| *x == t)).unwrap_or(rest.len());
    rest.splice(index..index, moved);
    rest
}

pub fn create_folder(conn: &Connection, name: &str, parent: Option<i64>) -> Result<i64> {
    conn.execute(
        "INSERT INTO folders (name, parent_id, position, created_at) VALUES (?, ?, ?, ?)",
        params![valid_name(name)?, parent, next_position(conn, parent)?, now_ms()],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn rename_folder(conn: &Connection, id: i64, name: &str) -> Result<()> {
    conn.execute("UPDATE folders SET name = ? WHERE id = ?", params![valid_name(name)?, id])?;
    Ok(())
}

pub fn set_folder_expanded(conn: &Connection, id: i64, expanded: bool) -> Result<()> {
    conn.execute("UPDATE folders SET expanded = ? WHERE id = ?", params![expanded, id])?;
    Ok(())
}

const SUBTREE: &str = "WITH RECURSIVE tree(id) AS (
        SELECT ?1 UNION SELECT f.id FROM folders f JOIN tree ON f.parent_id = tree.id)";

/// Deletes a folder. Its contents either move up one level or are deleted too.
pub fn delete_folder(conn: &mut Connection, id: i64, delete_contents: bool) -> Result<()> {
    let tx = conn.transaction()?;
    if delete_contents {
        tx.execute(
            &format!("{SUBTREE} DELETE FROM playlists WHERE folder_id IN (SELECT id FROM tree)"),
            [id],
        )?;
        // The whole subtree goes at once; check the parent links only at commit.
        tx.pragma_update(None, "defer_foreign_keys", true)?;
        tx.execute(
            &format!("{SUBTREE} DELETE FROM folders WHERE id IN (SELECT id FROM tree)"),
            [id],
        )?;
    } else {
        let parent: Option<i64> =
            tx.query_row("SELECT parent_id FROM folders WHERE id = ?", [id], |r| r.get(0))?;
        let base = next_position(&tx, parent)?;
        tx.execute(
            "UPDATE playlists SET folder_id = ?1, position = position + ?2 WHERE folder_id = ?3",
            params![parent, base, id],
        )?;
        tx.execute(
            "UPDATE folders SET parent_id = ?1, position = position + ?2 WHERE parent_id = ?3",
            params![parent, base, id],
        )?;
        tx.execute("DELETE FROM folders WHERE id = ?", [id])?;
    }
    tx.commit()?;
    Ok(())
}

/// Moves a playlist or folder into `parent`, in front of `before` or at the end.
pub fn move_item(
    conn: &mut Connection,
    kind: ItemKind,
    id: i64,
    parent: Option<i64>,
    before: Option<(ItemKind, i64)>,
) -> Result<()> {
    let tx = conn.transaction()?;
    if let (ItemKind::Folder, Some(parent)) = (kind, parent) {
        let inside: bool = tx.query_row(
            &format!("{SUBTREE} SELECT EXISTS(SELECT 1 FROM tree WHERE id = ?2)"),
            [id, parent],
            |r| r.get(0),
        )?;
        if inside {
            return Err(Error::msg("A folder cannot be moved into itself"));
        }
    }
    match kind {
        ItemKind::Playlist => {
            tx.execute("UPDATE playlists SET folder_id = ? WHERE id = ?", params![parent, id])?
        }
        ItemKind::Folder => {
            tx.execute("UPDATE folders SET parent_id = ? WHERE id = ?", params![parent, id])?
        }
    };

    let siblings: Vec<(ItemKind, i64)> = {
        let mut stmt = tx.prepare(
            "SELECT 0 AS kind, id, position FROM folders WHERE parent_id IS ?1
             UNION ALL SELECT 1, id, position FROM playlists WHERE folder_id IS ?1
             ORDER BY position, kind, id",
        )?;
        let rows = stmt.query_map([parent], |r| {
            let kind = if r.get::<_, i64>(0)? == 0 { ItemKind::Folder } else { ItemKind::Playlist };
            Ok((kind, r.get(1)?))
        })?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    for (position, (kind, id)) in reorder(siblings, &[(kind, id)], before).iter().enumerate() {
        let table = if *kind == ItemKind::Folder { "folders" } else { "playlists" };
        tx.execute(
            &format!("UPDATE {table} SET position = ? WHERE id = ?"),
            params![position as i64, id],
        )?;
    }
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    #[test]
    fn reorder_cases() {
        assert_eq!(reorder(vec![1, 2, 3, 4], &[4], Some(1)), [4, 1, 2, 3]);
        assert_eq!(reorder(vec![1, 2, 3, 4], &[1, 2], None), [3, 4, 1, 2]);
        assert_eq!(reorder(vec![1, 2, 3, 4], &[2, 3], Some(3)), [1, 2, 3, 4]);
        assert_eq!(reorder(vec![1, 2, 3, 4], &[1, 3], Some(4)), [2, 1, 3, 4]);
    }

    #[test]
    fn folders_nest_move_and_delete_safely() {
        let db = Db::in_memory();
        let mut conn = db.lock();
        let a = create_folder(&conn, "A", None).unwrap();
        let b = create_folder(&conn, "B", Some(a)).unwrap();
        let p = create_playlist(&conn, "P", Some(b)).unwrap();
        let q = create_playlist(&conn, "Q", None).unwrap();

        assert!(move_item(&mut conn, ItemKind::Folder, a, Some(b), None).is_err());
        assert!(move_item(&mut conn, ItemKind::Folder, a, Some(a), None).is_err());
        move_item(&mut conn, ItemKind::Playlist, q, Some(b), Some((ItemKind::Playlist, p))).unwrap();
        let org = organisation(&conn).unwrap();
        let inside: Vec<i64> =
            org.playlists.iter().filter(|x| x.folder_id == Some(b)).map(|x| x.id).collect();
        assert_eq!(inside, [q, p]);

        delete_folder(&mut conn, b, false).unwrap();
        assert!(organisation(&conn).unwrap().playlists.iter().all(|x| x.folder_id == Some(a)));

        create_folder(&conn, "C", Some(a)).unwrap();
        delete_folder(&mut conn, a, true).unwrap();
        let org = organisation(&conn).unwrap();
        assert!(org.playlists.is_empty() && org.folders.is_empty());
        assert!(create_playlist(&conn, "   ", None).is_err());
    }
}
