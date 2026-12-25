//! User edits: song details, likes, and removing songs.

use std::path::{Path, PathBuf};

use rusqlite::{params, Connection};
use serde::Deserialize;

use super::artwork::{read_image_file, ArtworkStore};
use super::import::{file_stamp, fingerprint};
use super::metadata::{self, ArtworkChange, Metadata};
use super::{queries, store};
use crate::db::{now_ms, Db};
use crate::error::{Error, Result};
use crate::settings::{Settings, WriteTags};

/// A change to one field: absent leaves it alone, null clears it.
fn present<'de, D, T>(deserializer: D) -> std::result::Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TrackEdit {
    pub title: Option<String>,
    #[serde(deserialize_with = "present")]
    pub artist: Option<Option<String>>,
    #[serde(deserialize_with = "present")]
    pub album: Option<Option<String>>,
    #[serde(deserialize_with = "present")]
    pub album_artist: Option<Option<String>>,
    #[serde(deserialize_with = "present")]
    pub genre: Option<Option<String>>,
    #[serde(deserialize_with = "present")]
    pub year: Option<Option<i64>>,
    #[serde(deserialize_with = "present")]
    pub track_no: Option<Option<i64>>,
    #[serde(deserialize_with = "present")]
    pub disc_no: Option<Option<i64>>,
    /// Path to a new picture, or null to remove the artwork.
    #[serde(deserialize_with = "present")]
    pub artwork: Option<Option<String>>,
}

fn text(value: &Option<String>) -> Option<String> {
    value.as_deref().map(str::trim).filter(|v| !v.is_empty()).map(String::from)
}

impl TrackEdit {
    fn apply(&self, meta: &mut Metadata) {
        if let Some(title) = self.title.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
            meta.title = title.to_string();
        }
        for (change, field) in [
            (&self.artist, &mut meta.artist),
            (&self.album, &mut meta.album),
            (&self.album_artist, &mut meta.album_artist),
            (&self.genre, &mut meta.genre),
        ] {
            if let Some(value) = change {
                *field = text(value);
            }
        }
        for (change, field) in [
            (self.year, &mut meta.year),
            (self.track_no, &mut meta.track_no),
            (self.disc_no, &mut meta.disc_no),
        ] {
            if let Some(value) = change {
                *field = value.filter(|n| (1..=9999).contains(n));
            }
        }
    }
}

/// Applies an edit to one or more songs. Returns a message for each file whose
/// tags could not be written; the library itself is updated either way.
pub fn edit_tracks(
    db: &Db,
    artwork: &ArtworkStore,
    settings: &Settings,
    ids: &[i64],
    edit: &TrackEdit,
) -> Result<Vec<String>> {
    let picture = match &edit.artwork {
        Some(Some(path)) => {
            let data = read_image_file(Path::new(path))?;
            Some((artwork.store(db, &data, settings.artwork_size)?, data))
        }
        _ => None,
    };

    let tracks = queries::tracks(&db.lock(), ids)?;
    let mut updated = Vec::with_capacity(tracks.len());
    {
        let mut conn = db.lock();
        let tx = conn.transaction()?;
        for track in &tracks {
            let mut meta = Metadata {
                title: track.title.clone(),
                artist: Some(track.artist.clone()).filter(|a| a != super::UNKNOWN_ARTIST),
                album: track.album.clone(),
                // Only an album artist that differs from the artist was set on purpose.
                album_artist: track.album_artist.clone().filter(|a| *a != track.artist),
                genre: track.genre.clone(),
                year: track.year,
                track_no: track.track_no,
                disc_no: track.disc_no,
                ..Default::default()
            };
            edit.apply(&mut meta);
            store::write_metadata(&tx, track.id, &meta)?;
            match &edit.artwork {
                Some(None) => {
                    tx.execute("UPDATE tracks SET artwork_id = NULL WHERE id = ?", [track.id])?;
                }
                Some(Some(_)) => {
                    let id = &picture.as_ref().expect("picture was loaded above").0;
                    tx.execute(
                        "UPDATE tracks SET artwork_id = ? WHERE id = ?",
                        params![id, track.id],
                    )?;
                }
                None => {}
            }
            tx.execute("UPDATE tracks SET edited = 1 WHERE id = ?", [track.id])?;
            updated.push((track, meta));
        }
        tx.commit()?;
        artwork.delete(&store::prune(&conn)?);
    }

    let mut problems = Vec::new();
    for (track, meta) in updated {
        let write = match settings.write_tags {
            WriteTags::Never => false,
            WriteTags::Managed => track.managed,
            WriteTags::All => true,
        };
        if !write || track.service.is_some() {
            continue;
        }
        let change = match (&edit.artwork, &picture) {
            (Some(None), _) => ArtworkChange::Remove,
            (Some(Some(_)), Some((_, data))) => ArtworkChange::Set(data.clone()),
            _ => ArtworkChange::Keep,
        };
        let path = PathBuf::from(&track.path);
        let result = metadata::write(&path, &meta, change).and_then(|()| {
            // Remember the new file state, or the next rescan would see a change.
            let (size, modified) = file_stamp(&path)?;
            db.lock().execute(
                "UPDATE tracks SET file_size = ?, modified_at = ?, fingerprint = ? WHERE id = ?",
                params![size, modified, fingerprint(&path)?, track.id],
            )?;
            Ok(())
        });
        if let Err(error) = result {
            problems.push(format!("{}: {error}", track.title));
        }
    }
    Ok(problems)
}

pub fn set_album_artwork(
    db: &Db,
    artwork: &ArtworkStore,
    settings: &Settings,
    album_id: i64,
    path: Option<String>,
) -> Result<Vec<String>> {
    let ids: Vec<i64> = {
        let conn = db.lock();
        conn.execute("UPDATE albums SET artwork_id = NULL WHERE id = ?", [album_id])?;
        let mut stmt = conn.prepare("SELECT id FROM tracks WHERE album_id = ?")?;
        let rows = stmt.query_map([album_id], |r| r.get(0))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    let edit = TrackEdit { artwork: Some(path), ..Default::default() };
    edit_tracks(db, artwork, settings, &ids, &edit)
}

pub fn set_liked(conn: &mut Connection, ids: &[i64], liked: bool) -> Result<()> {
    let tx = conn.transaction()?;
    let now = now_ms();
    for id in ids {
        if liked {
            tx.execute(
                "UPDATE tracks SET liked_at = COALESCE(liked_at, ?) WHERE id = ?",
                params![now, id],
            )?;
        } else {
            tx.execute("UPDATE tracks SET liked_at = NULL WHERE id = ?", [id])?;
        }
    }
    tx.commit()?;
    Ok(())
}

/// Removes songs from the library. Only copies Audify made itself can be
/// deleted along with them, and those go to the Recycle Bin.
pub fn remove_tracks(
    db: &Db,
    artwork: &ArtworkStore,
    ids: &[i64],
    delete_managed: bool,
) -> Result<Vec<String>> {
    let tracks = queries::tracks(&db.lock(), ids)?;
    let mut problems = Vec::new();
    {
        let mut conn = db.lock();
        let tx = conn.transaction()?;
        for track in &tracks {
            // The link goes too, whether the song was only online or both.
            tx.execute(
                "DELETE FROM online_songs WHERE track_id = ?1
                    OR id = (SELECT online_id FROM tracks WHERE id = ?1)",
                [track.id],
            )?;
            tx.execute("DELETE FROM tracks WHERE id = ?", [track.id])?;
            if track.service.is_none() {
                tx.execute("INSERT OR IGNORE INTO excluded_files (path) VALUES (?)", [&track.path])?;
            }
        }
        tx.commit()?;
        artwork.delete(&store::prune(&conn)?);
    }
    if delete_managed {
        for track in tracks.iter().filter(|t| t.managed) {
            let path = Path::new(&track.path);
            if path.is_file() {
                if let Err(error) = trash::delete(path) {
                    problems.push(format!("{}: {error}", track.title));
                }
            }
        }
    }
    Ok(problems)
}

/// Points a missing song at the file the user picked.
pub fn locate(db: &Db, track_id: i64, path: &Path) -> Result<()> {
    let taken: i64 = db.lock().query_row(
        "SELECT COUNT(*) FROM tracks WHERE path = ? AND id <> ?",
        params![super::import::display_path(path), track_id],
        |r| r.get(0),
    )?;
    if taken > 0 {
        return Err(Error::msg("That file already belongs to another song in your library"));
    }
    let details = metadata::read(path, false, false)?;
    let (file_size, modified_at) = file_stamp(path)?;
    let record = store::FileRecord {
        path: super::import::display_path(path),
        managed: false,
        fingerprint: fingerprint(path)?,
        file_size,
        modified_at,
        meta: details.meta,
        artwork_id: None,
    };
    let conn = db.lock();
    store::relink(&conn, track_id, &record)?;
    conn.execute(
        "UPDATE tracks SET duration = ? WHERE id = ?",
        params![record.meta.duration, track_id],
    )?;
    conn.execute("DELETE FROM waveforms WHERE track_id = ?", [track_id])?;
    Ok(())
}
