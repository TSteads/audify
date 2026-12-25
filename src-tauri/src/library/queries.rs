//! Read-only library queries.

use std::collections::{BTreeMap, HashMap};

use rusqlite::{params, params_from_iter, types::Value as SqlValue, Connection, Row};
use serde::Serialize;

use super::{credits, fold, Album, Artist, Credit, Genre, Sort, SortKey, Track, TrackIds, TrackSource};
use crate::error::Result;

const TRACK_COLUMNS: &str = "id, path, managed, title, artist_id, artist, album_id, album, \
    album_artist, genre, year, track_no, disc_no, duration, format, bitrate, sample_rate, \
    file_size, art_id, art_color, added_at, liked_at, play_count, last_played_at, missing, \
    online_id, service, url";

fn track_from_row(r: &Row) -> rusqlite::Result<Track> {
    Ok(Track {
        id: r.get(0)?,
        path: r.get(1)?,
        managed: r.get(2)?,
        title: r.get(3)?,
        artist_id: r.get(4)?,
        artist: r.get(5)?,
        artists: Vec::new(),
        album_id: r.get(6)?,
        album: r.get(7)?,
        album_artist: r.get(8)?,
        genre: r.get(9)?,
        year: r.get(10)?,
        track_no: r.get(11)?,
        disc_no: r.get(12)?,
        duration: r.get(13)?,
        format: r.get(14)?,
        bitrate: r.get(15)?,
        sample_rate: r.get(16)?,
        file_size: r.get(17)?,
        artwork: r.get(18)?,
        color: r.get(19)?,
        added_at: r.get(20)?,
        liked: r.get::<_, Option<i64>>(21)?.is_some(),
        play_count: r.get(22)?,
        last_played_at: r.get(23)?,
        missing: r.get(24)?,
        online_id: r.get(25)?,
        service: r.get(26)?,
        url: r.get(27)?,
    })
}

pub fn track(conn: &Connection, id: i64) -> Result<Option<Track>> {
    Ok(tracks(conn, &[id])?.pop())
}

/// Returns the requested tracks in the order asked for. Unknown ids are skipped.
pub fn tracks(conn: &Connection, ids: &[i64]) -> Result<Vec<Track>> {
    credits::ensure(conn)?;
    let mut found = HashMap::with_capacity(ids.len());
    for chunk in ids.chunks(500) {
        let marks = vec!["?"; chunk.len()].join(",");
        let sql = format!("SELECT {TRACK_COLUMNS} FROM track_view WHERE id IN ({marks})");
        let mut stmt = conn.prepare_cached(&sql)?;
        let rows = stmt.query_map(params_from_iter(chunk), track_from_row)?;
        for row in rows {
            let track = row?;
            found.insert(track.id, track);
        }
        let mut stmt = conn.prepare_cached(&format!(
            "SELECT c.track_id, ar.id, ar.name FROM credits c JOIN artists ar ON ar.id = c.artist_id
             WHERE c.track_id IN ({marks}) AND c.role <> {} ORDER BY c.track_id, c.position",
            credits::ALBUM
        ))?;
        let mut rows = stmt.query(params_from_iter(chunk))?;
        while let Some(row) = rows.next()? {
            if let Some(track) = found.get_mut(&row.get(0)?) {
                track.artists.push(Credit { id: row.get(1)?, name: row.get(2)? });
            }
        }
    }
    Ok(ids.iter().filter_map(|id| found.get(id).cloned()).collect())
}

/// Escapes the wildcard characters LIKE treats specially.
fn like_pattern(token: &str) -> String {
    let escaped = token.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
    format!("%{escaped}%")
}

/// Limits songs to those of one music service, or to the user's own files with
/// "files". `service` and `online` are the columns to look at.
fn of_service(which: &str, service: &str, online: &str, args: &mut Vec<SqlValue>) -> String {
    if which == "files" {
        return format!("{online} IS NULL");
    }
    args.push(which.to_string().into());
    format!("{service} = ?")
}

/// Sorts by the letters of a name, so "“Quoted”" and "#tag" are not all in front
/// of A. Names without any letters or numbers go last.
fn by_name(column: &str, dir: &str) -> String {
    let bare = format!("LTRIM({column}, ' !\"#$%&''()*+,-./:;<=>?@[\\]^_`{{|}}~“”‘’„«»¡¿…·•★☆')");
    format!("{bare} = '', {bare} COLLATE NOCASE {dir}, {column} COLLATE NOCASE {dir}")
}

/// Resolves a source, sort order and optional filters (text, and what
/// `of_service` takes) to an ordered id list.
pub fn track_ids(
    conn: &Connection,
    source: &TrackSource,
    sort: Option<&Sort>,
    filter: Option<&str>,
    service: Option<&str>,
) -> Result<TrackIds> {
    let is_playlist = matches!(source, TrackSource::Playlist { .. });
    let mut args: Vec<SqlValue> = Vec::new();

    let by_title = format!("{}, t.id", by_name("t.title", "ASC"));
    let (from, mut filters, natural): (&str, Vec<String>, &str) = match source {
        TrackSource::All => ("track_view t", vec![], &by_title),
        TrackSource::Liked => {
            ("track_view t", vec!["t.liked_at IS NOT NULL".into()], "t.liked_at DESC, t.id DESC")
        }
        TrackSource::RecentlyAdded => ("track_view t", vec![], "t.added_at DESC, t.id DESC"),
        TrackSource::RecentlyPlayed => (
            "track_view t",
            vec!["t.last_played_at IS NOT NULL".into()],
            "t.last_played_at DESC",
        ),
        TrackSource::Missing => ("track_view t", vec!["t.missing = 1".into()], "t.path"),
        TrackSource::Installed => {
            ("track_view t", vec!["t.online_id IS NULL".into()], "t.added_at DESC, t.id DESC")
        }
        TrackSource::Genre { name } => {
            args.push(name.clone().into());
            (
                "track_view t",
                vec!["t.genre = ? COLLATE NOCASE".into()],
                "t.artist COLLATE NOCASE, t.album COLLATE NOCASE, t.disc_no, t.track_no, t.title COLLATE NOCASE",
            )
        }
        TrackSource::Artist { id } => {
            credits::ensure(conn)?;
            args.push((*id).into());
            (
                "credits c JOIN track_view t ON t.id = c.track_id",
                vec!["c.artist_id = ?".into()],
                "t.play_count DESC, t.title COLLATE NOCASE",
            )
        }
        TrackSource::Album { id } => {
            args.push((*id).into());
            (
                "track_view t",
                vec!["t.album_id = ?".into()],
                "COALESCE(t.disc_no, 1), COALESCE(t.track_no, 9999), t.title COLLATE NOCASE",
            )
        }
        TrackSource::Playlist { id } => {
            args.push((*id).into());
            (
                "playlist_tracks pt JOIN track_view t ON t.id = pt.track_id",
                vec!["pt.playlist_id = ?".into()],
                "pt.position",
            )
        }
    };

    if let Some(text) = filter {
        for token in fold(text).split(' ').filter(|t| !t.is_empty()) {
            filters.push("t.search_text LIKE ? ESCAPE '\\'".into());
            args.push(like_pattern(token).into());
        }
    }

    let added = if is_playlist { "pt.added_at" } else { "t.added_at" };
    let order = match sort {
        None => natural.to_string(),
        Some(sort) => {
            let dir = if sort.desc { "DESC" } else { "ASC" };
            let album = "t.album COLLATE NOCASE";
            let inside = "COALESCE(t.disc_no, 1), COALESCE(t.track_no, 9999)";
            match sort.key {
                SortKey::Default => natural.to_string(),
                SortKey::Title => format!("{}, t.id", by_name("t.title", dir)),
                SortKey::Artist => {
                    format!(
                        "{}, {album}, {inside}, t.title COLLATE NOCASE",
                        by_name("t.artist", dir)
                    )
                }
                // Songs without an album always go last.
                SortKey::Album => {
                    format!(
                        "t.album IS NULL, {}, {inside}, t.title COLLATE NOCASE",
                        by_name("t.album", dir)
                    )
                }
                SortKey::AddedAt => format!("{added} {dir}, t.id {dir}"),
                SortKey::Duration => format!("t.duration {dir}, t.id"),
                SortKey::Year => format!("t.year IS NULL, t.year {dir}, {album}, {inside}"),
                SortKey::PlayCount => format!("t.play_count {dir}, t.title COLLATE NOCASE"),
            }
        }
    };

    let condition =
        if filters.is_empty() { String::new() } else { format!("WHERE {}", filters.join(" AND ")) };
    let entry = if is_playlist { "pt.id" } else { "NULL" };
    let sql = format!(
        "SELECT t.id, t.duration, {entry}, IIF(t.online_id IS NULL, 'files', t.service)
         FROM {from} {condition} ORDER BY {order}"
    );

    let mut stmt = conn.prepare_cached(&sql)?;
    let mut rows = stmt.query(params_from_iter(args))?;
    let mut result = TrackIds { entries: is_playlist.then(Vec::new), ..Default::default() };
    while let Some(row) = rows.next()? {
        // Counted for all of them, so each tab can say how much it has.
        let from: String = row.get(3)?;
        let wanted = service.is_none_or(|service| service == from);
        *result.services.entry(from).or_default() += 1;
        if !wanted {
            continue;
        }
        result.ids.push(row.get(0)?);
        result.duration += row.get::<_, f64>(1)?;
        if let Some(entries) = &mut result.entries {
            entries.push(row.get(2)?);
        }
    }
    Ok(result)
}

const ALBUM_SELECT: &str = "SELECT al.id, al.title, al.artist_id, ar.name, al.year,
        COALESCE(al.artwork_id, (SELECT art_id FROM track_view WHERE album_id = al.id AND art_id IS NOT NULL
            ORDER BY artwork_id IS NULL LIMIT 1)) AS art,
        COUNT(t.id), COALESCE(SUM(t.duration), 0), COALESCE(MAX(t.added_at), 0)
    FROM albums al
    JOIN artists ar ON ar.id = al.artist_id
    JOIN tracks t ON t.album_id = al.id";

fn albums_where(conn: &Connection, tail: &str, args: &[SqlValue]) -> Result<Vec<Album>> {
    let sql = format!(
        "SELECT a.*, aw.color FROM ({ALBUM_SELECT} {tail}) a LEFT JOIN artworks aw ON aw.id = a.art"
    );
    let mut stmt = conn.prepare_cached(&sql)?;
    let rows = stmt.query_map(params_from_iter(args), |r| {
        Ok(Album {
            id: r.get(0)?,
            title: r.get(1)?,
            artist_id: r.get(2)?,
            artist: r.get(3)?,
            artists: Vec::new(),
            year: r.get(4)?,
            artwork: r.get(5)?,
            track_count: r.get(6)?,
            duration: r.get(7)?,
            added_at: r.get(8)?,
            color: r.get(9)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn albums(conn: &Connection, service: Option<&str>) -> Result<Vec<Album>> {
    let mut args = Vec::new();
    let only = service.map_or(String::new(), |service| {
        let condition = of_service(service, "os.service", "t.online_id", &mut args);
        format!("LEFT JOIN online_songs os ON os.id = t.online_id WHERE {condition}")
    });
    albums_where(conn, &format!("{only} GROUP BY al.id ORDER BY al.title COLLATE NOCASE"), &args)
}

pub fn recent_albums(conn: &Connection, limit: i64) -> Result<Vec<Album>> {
    albums_where(
        conn,
        "GROUP BY al.id ORDER BY MAX(t.added_at) DESC, al.id DESC LIMIT ?",
        &[limit.into()],
    )
}

pub fn album(conn: &Connection, id: i64) -> Result<Option<Album>> {
    credits::ensure(conn)?;
    let mut album = albums_where(conn, "WHERE al.id = ? GROUP BY al.id", &[id.into()])?.pop();
    if let Some(album) = &mut album {
        album.artists = conn
            .prepare_cached(
                "SELECT ar.id, ar.name FROM album_credits c JOIN artists ar ON ar.id = c.artist_id
                 WHERE c.album_id = ? ORDER BY c.position",
            )?
            .query_map([id], |r| Ok(Credit { id: r.get(0)?, name: r.get(1)? }))?
            .collect::<rusqlite::Result<_>>()?;
    }
    Ok(album)
}

/// Albums by the artist, followed by albums they only appear on.
pub fn artist_albums(conn: &Connection, artist_id: i64) -> Result<Vec<Album>> {
    credits::ensure(conn)?;
    albums_where(
        conn,
        "WHERE al.id IN (SELECT album_id FROM album_credits WHERE artist_id = ?1
                         UNION SELECT s.album_id FROM credits c JOIN tracks s ON s.id = c.track_id
                         WHERE c.artist_id = ?1)
         GROUP BY al.id
         ORDER BY al.id NOT IN (SELECT album_id FROM album_credits WHERE artist_id = ?1),
                  al.year DESC, al.title COLLATE NOCASE",
        &[artist_id.into()],
    )
}

/// Everyone credited on a song or its album. `only` is a condition on either.
///
/// SQLite takes `art_id` from the row that wins `MAX`, so each artist shows
/// the artwork of their most played song that has any.
fn artists_where(conn: &Connection, only: &str, args: &[SqlValue]) -> Result<Vec<Artist>> {
    credits::ensure(conn)?;
    let sql = format!(
        "WITH heard AS (
             SELECT track_id, SUM(seconds) AS seconds FROM plays WHERE track_id IS NOT NULL GROUP BY track_id
         ), totals AS (
             SELECT c.artist_id, COUNT(*) AS tracks, t.art_id,
                    SUM(t.play_count) AS plays, COALESCE(SUM(h.seconds), 0.0) AS seconds,
                    MAX(CASE WHEN t.art_id IS NULL THEN -1 ELSE t.play_count END)
             FROM credits c JOIN track_view t ON t.id = c.track_id
             LEFT JOIN heard h ON h.track_id = t.id {only} GROUP BY c.artist_id
         )
         SELECT ar.id, ar.name, c.tracks,
                (SELECT COUNT(*) FROM album_credits al WHERE al.artist_id = ar.id), c.art_id, aw.color,
                c.plays, c.seconds
         FROM totals c
         JOIN artists ar ON ar.id = c.artist_id
         LEFT JOIN artworks aw ON aw.id = c.art_id
         ORDER BY ar.name COLLATE NOCASE"
    );
    let mut stmt = conn.prepare_cached(&sql)?;
    let rows = stmt.query_map(params_from_iter(args), |r| {
        let name: String = r.get(1)?;
        Ok(Artist {
            id: r.get(0)?,
            divisible: credits::is_divisible(&name),
            name,
            track_count: r.get(2)?,
            album_count: r.get(3)?,
            artwork: r.get(4)?,
            color: r.get(5)?,
            plays: r.get(6)?,
            seconds: r.get(7)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn artists(conn: &Connection, service: Option<&str>) -> Result<Vec<Artist>> {
    let mut args = Vec::new();
    let only = service.map_or(String::new(), |service| {
        format!("WHERE {}", of_service(service, "t.service", "t.online_id", &mut args))
    });
    artists_where(conn, &only, &args)
}

pub fn artist(conn: &Connection, id: i64) -> Result<Option<Artist>> {
    Ok(artists_where(conn, "WHERE c.artist_id = ?", &[id.into()])?.pop())
}

pub fn genres(conn: &Connection, service: Option<&str>) -> Result<Vec<Genre>> {
    let mut args = Vec::new();
    let only = service.map_or(String::new(), |service| {
        format!("AND {}", of_service(service, "service", "online_id", &mut args))
    });
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT g.name, g.tracks, g.art, aw.color FROM (
            SELECT MIN(genre) AS name, COUNT(*) AS tracks, MAX(art_id) AS art
            FROM track_view WHERE genre IS NOT NULL AND genre <> '' {only}
            GROUP BY genre COLLATE NOCASE) g
         LEFT JOIN artworks aw ON aw.id = g.art ORDER BY g.name COLLATE NOCASE"
    ))?;
    let rows = stmt.query_map(params_from_iter(args), |r| {
        Ok(Genre { name: r.get(0)?, track_count: r.get(1)?, artwork: r.get(2)?, color: r.get(3)? })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryStats {
    pub tracks: i64,
    pub albums: i64,
    pub artists: i64,
    pub liked: i64,
    pub missing: i64,
    pub duration: f64,
    pub size: i64,
    /// How many songs come from each music service, and from "files".
    pub services: BTreeMap<String, i64>,
}

pub fn stats(conn: &Connection) -> Result<LibraryStats> {
    credits::ensure(conn)?;
    let services = conn
        .prepare_cached(
            "SELECT CASE WHEN t.online_id IS NULL THEN 'files' ELSE os.service END, COUNT(*)
             FROM tracks t LEFT JOIN online_songs os ON os.id = t.online_id GROUP BY 1",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(conn.query_row(
        "SELECT COUNT(*), COUNT(DISTINCT album_id), (SELECT COUNT(DISTINCT artist_id) FROM credits),
                COUNT(liked_at),
                COALESCE(SUM(missing), 0), COALESCE(SUM(duration), 0.0), COALESCE(SUM(file_size), 0)
         FROM tracks",
        [],
        |r| {
            Ok(LibraryStats {
                tracks: r.get(0)?,
                albums: r.get(1)?,
                artists: r.get(2)?,
                liked: r.get(3)?,
                missing: r.get(4)?,
                duration: r.get(5)?,
                size: r.get(6)?,
                services,
            })
        },
    )?)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResults {
    pub songs: TrackIds,
    pub albums: Vec<Album>,
    pub artists: Vec<Artist>,
    pub genres: Vec<Genre>,
    pub playlists: Vec<i64>,
}

pub fn search(conn: &Connection, text: &str, sort: Option<&Sort>) -> Result<SearchResults> {
    let query = fold(text);
    let tokens: Vec<&str> = query.split(' ').filter(|t| !t.is_empty()).collect();
    let matches = |name: &str| {
        let name = fold(name);
        tokens.iter().all(|t| name.contains(t))
    };
    // 0 = starts with the query, 1 = contains it, 2 = matched word by word.
    let rank = |name: &str| {
        let name = fold(name);
        if name.starts_with(&query) {
            0
        } else if name.contains(&query) {
            1
        } else {
            2
        }
    };

    let mut songs = track_ids(conn, &TrackSource::All, sort, Some(&query), None)?;
    if sort.is_none_or(|s| s.key == SortKey::Default) {
        // Best title matches first; the sort is stable, so ties stay alphabetical.
        let mut titles = HashMap::new();
        let mut stmt = conn.prepare_cached("SELECT title FROM tracks WHERE id = ?")?;
        for id in &songs.ids {
            titles.insert(*id, rank(&stmt.query_row([id], |r| r.get::<_, String>(0))?));
        }
        songs.ids.sort_by_key(|id| titles[id]);
    }

    let mut albums = albums(conn, None)?;
    albums.retain(|a| matches(&format!("{} {}", a.title, a.artist)));
    albums.sort_by_key(|a| rank(&a.title));
    let mut artists = artists(conn, None)?;
    artists.retain(|a| matches(&a.name));
    artists.sort_by_key(|a| rank(&a.name));
    let mut genres = genres(conn, None)?;
    genres.retain(|g| matches(&g.name));

    let mut stmt = conn.prepare_cached("SELECT id, name, description FROM playlists")?;
    let mut playlists = Vec::new();
    let rows = stmt.query_map([], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
    })?;
    for row in rows {
        let (id, name, description) = row?;
        if matches(&format!("{name} {description}")) {
            playlists.push((rank(&name), id));
        }
    }
    playlists.sort();

    Ok(SearchResults {
        songs,
        albums,
        artists,
        genres,
        playlists: playlists.into_iter().map(|(_, id)| id).collect(),
    })
}

/// Album covers for a playlist's automatic artwork: up to four different ones.
pub fn playlist_covers(conn: &Connection, playlist_id: i64) -> Result<Vec<String>> {
    let mut stmt = conn.prepare_cached(
        "SELECT t.art_id FROM playlist_tracks pt JOIN track_view t ON t.id = pt.track_id
         WHERE pt.playlist_id = ? AND t.art_id IS NOT NULL
         GROUP BY t.art_id ORDER BY MIN(pt.position) LIMIT 4",
    )?;
    let rows = stmt.query_map(params![playlist_id], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    #[test]
    fn sorts_by_letters() {
        let conn = Connection::open_in_memory().unwrap();
        let order = by_name("column1", "ASC");
        let names: Vec<String> = conn
            .prepare(&format!(
                "SELECT * FROM (VALUES ('%%%'), ('Zed'), ('#beta'), ('''Coda'''), ('“alpha”')) ORDER BY {order}"
            ))
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(names, ["“alpha”", "#beta", "'Coda'", "Zed", "%%%"]);
    }

    #[test]
    fn limits_lists_to_a_service() {
        let db = Db::in_memory();
        let conn = db.lock();
        conn.execute_batch(
            "INSERT INTO artists (id, name, key) VALUES (1, 'Ada', 'ada'), (2, 'Bo', 'bo');
             INSERT INTO albums (id, title, key, artist_id) VALUES (1, 'One', 'one', 1);
             INSERT INTO online_songs (id, service, service_id, url, title, added_at)
                VALUES (1, 'spotify', 'a', 'u', 'x', 0), (2, 'youtube', 'b', 'v', 'y', 0);
             INSERT INTO tracks (path, title, artist_id, album_id, genre, fingerprint, added_at, online_id)
                VALUES ('1', 'x', 1, 1, 'Pop', '', 1, 1), ('2', 'y', 2, NULL, NULL, '', 2, 2),
                       ('3', 'z', 2, NULL, 'Rock', '', 3, NULL);",
        )
        .unwrap();
        let songs = |service| track_ids(&conn, &TrackSource::All, None, None, service).unwrap();
        assert_eq!(songs(None).ids.len(), 3);
        assert_eq!(songs(Some("spotify")).ids.len(), 1);
        assert_eq!(songs(Some("files")).ids.len(), 1);
        // The tabs keep their numbers whichever is picked.
        assert_eq!(songs(Some("spotify")).services, songs(None).services);
        assert_eq!(songs(None).services, stats(&conn).unwrap().services);

        let names = |service| -> Vec<String> {
            artists(&conn, service).unwrap().into_iter().map(|a| a.name).collect()
        };
        assert_eq!(names(None), ["Ada", "Bo"]);
        assert_eq!(names(Some("youtube")), ["Bo"]);
        assert_eq!(albums(&conn, Some("spotify")).unwrap().len(), 1);
        assert!(albums(&conn, Some("files")).unwrap().is_empty());
        assert_eq!(genres(&conn, Some("files")).unwrap()[0].name, "Rock");
    }
}
