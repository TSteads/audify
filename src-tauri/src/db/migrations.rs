//! Forward-only schema migrations, tracked with SQLite's `user_version`.
//!
//! Never edit a migration that has shipped. Append a new one instead, so
//! existing libraries are upgraded in place and no user data is lost.

use rusqlite::Connection;

use crate::error::{Error, Result};

const MIGRATIONS: &[&str] = &[
    // 1: initial schema
    r#"
    CREATE TABLE artworks (
        id         TEXT PRIMARY KEY,
        color      TEXT NOT NULL,
        created_at INTEGER NOT NULL
    );

    CREATE TABLE artists (
        id   INTEGER PRIMARY KEY,
        name TEXT NOT NULL,
        key  TEXT NOT NULL UNIQUE
    );

    CREATE TABLE albums (
        id         INTEGER PRIMARY KEY,
        title      TEXT NOT NULL,
        key        TEXT NOT NULL,
        artist_id  INTEGER NOT NULL REFERENCES artists(id),
        year       INTEGER,
        artwork_id TEXT REFERENCES artworks(id),
        UNIQUE (key, artist_id)
    );
    CREATE INDEX idx_albums_artist ON albums(artist_id);

    CREATE TABLE tracks (
        id              INTEGER PRIMARY KEY,
        path            TEXT NOT NULL UNIQUE COLLATE NOCASE,
        managed         INTEGER NOT NULL DEFAULT 0,
        title           TEXT NOT NULL,
        artist_id       INTEGER NOT NULL REFERENCES artists(id),
        album_id        INTEGER REFERENCES albums(id),
        genre           TEXT,
        year            INTEGER,
        track_no        INTEGER,
        disc_no         INTEGER,
        duration        REAL NOT NULL DEFAULT 0,
        format          TEXT NOT NULL DEFAULT '',
        bitrate         INTEGER,
        sample_rate     INTEGER,
        channels        INTEGER,
        file_size       INTEGER NOT NULL DEFAULT 0,
        modified_at     INTEGER NOT NULL DEFAULT 0,
        fingerprint     TEXT NOT NULL,
        artwork_id      TEXT REFERENCES artworks(id),
        added_at        INTEGER NOT NULL,
        liked_at        INTEGER,
        play_count      INTEGER NOT NULL DEFAULT 0,
        last_played_at  INTEGER,
        edited          INTEGER NOT NULL DEFAULT 0,
        missing         INTEGER NOT NULL DEFAULT 0,
        search_text     TEXT NOT NULL DEFAULT ''
    );
    CREATE INDEX idx_tracks_artist ON tracks(artist_id);
    CREATE INDEX idx_tracks_album ON tracks(album_id);
    CREATE INDEX idx_tracks_genre ON tracks(genre);
    CREATE INDEX idx_tracks_added ON tracks(added_at);
    CREATE INDEX idx_tracks_liked ON tracks(liked_at) WHERE liked_at IS NOT NULL;
    CREATE INDEX idx_tracks_played ON tracks(last_played_at) WHERE last_played_at IS NOT NULL;
    CREATE INDEX idx_tracks_fingerprint ON tracks(fingerprint);

    CREATE TABLE folders (
        id         INTEGER PRIMARY KEY,
        name       TEXT NOT NULL,
        parent_id  INTEGER REFERENCES folders(id),
        position   INTEGER NOT NULL DEFAULT 0,
        expanded   INTEGER NOT NULL DEFAULT 1,
        created_at INTEGER NOT NULL
    );

    CREATE TABLE playlists (
        id          INTEGER PRIMARY KEY,
        name        TEXT NOT NULL,
        description TEXT NOT NULL DEFAULT '',
        artwork_id  TEXT REFERENCES artworks(id),
        folder_id   INTEGER REFERENCES folders(id),
        position    INTEGER NOT NULL DEFAULT 0,
        created_at  INTEGER NOT NULL,
        updated_at  INTEGER NOT NULL
    );

    CREATE TABLE playlist_tracks (
        id          INTEGER PRIMARY KEY,
        playlist_id INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
        track_id    INTEGER NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
        position    INTEGER NOT NULL,
        added_at    INTEGER NOT NULL
    );
    CREATE INDEX idx_playlist_tracks ON playlist_tracks(playlist_id, position);
    CREATE INDEX idx_playlist_tracks_track ON playlist_tracks(track_id);

    CREATE TABLE history (
        id        INTEGER PRIMARY KEY,
        track_id  INTEGER NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
        played_at INTEGER NOT NULL
    );
    CREATE INDEX idx_history_played ON history(played_at);
    CREATE INDEX idx_history_track ON history(track_id);

    CREATE TABLE waveforms (
        track_id INTEGER PRIMARY KEY REFERENCES tracks(id) ON DELETE CASCADE,
        peaks    BLOB NOT NULL
    );

    CREATE TABLE music_folders (
        id           INTEGER PRIMARY KEY,
        path         TEXT NOT NULL UNIQUE COLLATE NOCASE,
        added_at     INTEGER NOT NULL,
        last_scan_at INTEGER
    );

    -- Files the user removed from the library, so a rescan does not bring them back.
    CREATE TABLE excluded_files (
        path TEXT PRIMARY KEY COLLATE NOCASE
    );

    CREATE TABLE settings (
        key   TEXT PRIMARY KEY,
        value TEXT NOT NULL
    );

    CREATE TABLE app_state (
        key   TEXT PRIMARY KEY,
        value TEXT NOT NULL
    );

    CREATE VIEW track_view AS
        SELECT t.*, ar.name AS artist, al.title AS album,
               al.artist_id AS album_artist_id, aa.name AS album_artist,
               COALESCE(t.artwork_id, al.artwork_id) AS art_id,
               aw.color AS art_color
        FROM tracks t
        JOIN artists ar ON ar.id = t.artist_id
        LEFT JOIN albums al ON al.id = t.album_id
        LEFT JOIN artists aa ON aa.id = al.artist_id
        LEFT JOIN artworks aw ON aw.id = COALESCE(t.artwork_id, al.artwork_id);
    "#,
    // 2: imports with review and history, online links, connected accounts
    r#"
    -- One import: a list of things that were found, and what became of them.
    CREATE TABLE import_batches (
        id          INTEGER PRIMARY KEY,
        source      TEXT NOT NULL,
        name        TEXT NOT NULL,
        url         TEXT,
        artwork_url TEXT,
        -- Identifies a list on a service, such as "spotify:playlist:37i9".
        origin      TEXT,
        state       TEXT NOT NULL,
        error       TEXT,
        options     TEXT NOT NULL DEFAULT '{}',
        playlist_id INTEGER REFERENCES playlists(id) ON DELETE SET NULL,
        created_at  INTEGER NOT NULL
    );

    CREATE TABLE import_items (
        id          INTEGER PRIMARY KEY,
        batch_id    INTEGER NOT NULL REFERENCES import_batches(id) ON DELETE CASCADE,
        position    INTEGER NOT NULL,
        kind        TEXT NOT NULL,
        status      TEXT NOT NULL,
        title       TEXT NOT NULL,
        artist      TEXT,
        album       TEXT,
        duration    REAL,
        artwork_id  TEXT,
        artwork_url TEXT,
        service     TEXT,
        service_id  TEXT,
        url         TEXT,
        path        TEXT,
        offered     INTEGER NOT NULL DEFAULT 0,
        note        TEXT,
        match_id    INTEGER REFERENCES tracks(id) ON DELETE SET NULL,
        match_level TEXT,
        -- Already put into the chosen playlist.
        placed      INTEGER NOT NULL DEFAULT 0,
        track_id    INTEGER REFERENCES tracks(id) ON DELETE SET NULL
    );
    CREATE INDEX idx_import_items ON import_items(batch_id, position);
    CREATE INDEX idx_import_items_match ON import_items(match_id);
    CREATE INDEX idx_import_items_track ON import_items(track_id);

    -- Songs known only by their details and a link. `track_id` is set once the
    -- song is in the library as well.
    CREATE TABLE online_songs (
        id          INTEGER PRIMARY KEY,
        service     TEXT NOT NULL,
        service_id  TEXT NOT NULL,
        url         TEXT NOT NULL,
        title       TEXT NOT NULL,
        artist      TEXT,
        album       TEXT,
        duration    REAL,
        artwork_url TEXT,
        offered     INTEGER NOT NULL DEFAULT 0,
        track_id    INTEGER REFERENCES tracks(id) ON DELETE SET NULL,
        added_at    INTEGER NOT NULL,
        UNIQUE (service, service_id)
    );
    CREATE INDEX idx_online_songs_track ON online_songs(track_id);

    -- Places in playlists that wait for a song to be found.
    CREATE TABLE playlist_gaps (
        id           INTEGER PRIMARY KEY,
        playlist_id  INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
        song_id      INTEGER NOT NULL REFERENCES online_songs(id) ON DELETE CASCADE,
        source_index INTEGER NOT NULL
    );
    CREATE INDEX idx_playlist_gaps ON playlist_gaps(playlist_id, source_index);
    CREATE INDEX idx_playlist_gaps_song ON playlist_gaps(song_id);
    -- Where an entry was in the list it came from, to fill gaps at the right place.
    ALTER TABLE playlist_tracks ADD COLUMN source_index INTEGER;
    ALTER TABLE playlists ADD COLUMN origin TEXT;

    CREATE TABLE online_artists (
        id          INTEGER PRIMARY KEY,
        service     TEXT NOT NULL,
        service_id  TEXT NOT NULL,
        url         TEXT NOT NULL,
        name        TEXT NOT NULL,
        artwork_url TEXT,
        added_at    INTEGER NOT NULL,
        UNIQUE (service, service_id)
    );

    -- `sealed` is encrypted for the current Windows user.
    CREATE TABLE accounts (
        service   TEXT PRIMARY KEY,
        client_id TEXT NOT NULL,
        sealed    BLOB NOT NULL,
        name      TEXT,
        url       TEXT,
        image_url TEXT
    );
    "#,
    // 3: Likes from other services, waiting for the song to be found. Once it
    // is, the like moves on to the song itself.
    r#"
    ALTER TABLE online_songs ADD COLUMN liked_at INTEGER;
    "#,
    // 4: Online songs become songs of the library that the service's own player
    // plays. `store::add_entries` creates them for the links saved so far.
    r#"
    ALTER TABLE tracks ADD COLUMN online_id INTEGER REFERENCES online_songs(id) ON DELETE CASCADE;
    CREATE UNIQUE INDEX idx_tracks_online ON tracks(online_id) WHERE online_id IS NOT NULL;

    DROP VIEW track_view;
    CREATE VIEW track_view AS
        SELECT t.*, ar.name AS artist, al.title AS album,
               al.artist_id AS album_artist_id, aa.name AS album_artist,
               COALESCE(t.artwork_id, al.artwork_id, os.artwork_url) AS art_id,
               aw.color AS art_color,
               os.service AS service, os.url AS url
        FROM tracks t
        JOIN artists ar ON ar.id = t.artist_id
        LEFT JOIN albums al ON al.id = t.album_id
        LEFT JOIN artists aa ON aa.id = al.artist_id
        LEFT JOIN online_songs os ON os.id = t.online_id
        LEFT JOIN artworks aw ON aw.id = COALESCE(t.artwork_id, al.artwork_id);
    "#,
    // 5: The history also knows how long each song was listened to, for the
    // yearly look back, and outlives the songs. Plays from before only count
    // with the least time that made them a play.
    r#"
    CREATE TABLE plays (
        id         INTEGER PRIMARY KEY,
        track_id   INTEGER REFERENCES tracks(id) ON DELETE SET NULL,
        title      TEXT NOT NULL,
        artist     TEXT NOT NULL,
        album      TEXT,
        genre      TEXT,
        artwork    TEXT,
        started_at INTEGER NOT NULL,
        seconds    REAL NOT NULL
    );
    CREATE INDEX idx_plays_started ON plays(started_at);
    CREATE INDEX idx_plays_track ON plays(track_id);

    INSERT INTO plays (track_id, title, artist, album, genre, artwork, started_at, seconds)
        SELECT t.id, t.title, t.artist, t.album, t.genre, t.art_id, h.played_at,
               CASE WHEN t.duration > 0 THEN MIN(10, t.duration / 2) ELSE 10 END
        FROM history h JOIN track_view t ON t.id = h.track_id ORDER BY h.id;
    DROP TABLE history;
    "#,
    // 6: The artists of songs that several people made, one by one. All of it is
    // worked out from the songs by `library::credits`, except for the rules.
    r#"
    CREATE TABLE credits (
        track_id  INTEGER NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
        artist_id INTEGER NOT NULL REFERENCES artists(id),
        position  INTEGER NOT NULL,
        -- 0 = artist, 1 = named in the title, 2 = only artist of the album.
        role      INTEGER NOT NULL,
        PRIMARY KEY (track_id, artist_id)
    ) WITHOUT ROWID;
    CREATE INDEX idx_credits_artist ON credits(artist_id);
    CREATE TABLE album_credits (
        album_id  INTEGER NOT NULL REFERENCES albums(id) ON DELETE CASCADE,
        artist_id INTEGER NOT NULL REFERENCES artists(id),
        position  INTEGER NOT NULL,
        PRIMARY KEY (album_id, artist_id)
    ) WITHOUT ROWID;
    CREATE INDEX idx_album_credits_artist ON album_credits(artist_id);

    -- Names the user said are one artist (0) or several (1).
    CREATE TABLE artist_rules (
        key   TEXT PRIMARY KEY,
        split INTEGER NOT NULL
    );

    -- Has a row while the credits are out of date.
    CREATE TABLE credits_stale (id INTEGER PRIMARY KEY);
    INSERT INTO credits_stale (id) VALUES (1);
    CREATE TRIGGER credits_song_added AFTER INSERT ON tracks
        BEGIN INSERT OR IGNORE INTO credits_stale (id) VALUES (1); END;
    CREATE TRIGGER credits_song_changed AFTER UPDATE OF title, artist_id, album_id ON tracks
        BEGIN INSERT OR IGNORE INTO credits_stale (id) VALUES (1); END;
    CREATE TRIGGER credits_album_changed AFTER UPDATE OF artist_id ON albums
        BEGIN INSERT OR IGNORE INTO credits_stale (id) VALUES (1); END;
    "#,
];

/// The migration that also needs code.
const ONLINE_ENTRIES: usize = 3;

pub fn run(conn: &mut Connection) -> Result<()> {
    let current: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    let latest = MIGRATIONS.len() as i64;
    run_to(conn, current.max(latest))?;
    if current < latest {
        log::info!("database migrated from version {current} to {latest}");
    }
    Ok(())
}

/// Brings a library to a certain version.
pub fn run_to(conn: &mut Connection, version: i64) -> Result<()> {
    let current: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version > MIGRATIONS.len() as i64 {
        return Err(Error::msg(
            "This was created by a newer version of Audify. Please update the app.",
        ));
    }
    for (index, sql) in MIGRATIONS.iter().enumerate().take(version.max(0) as usize).skip(current as usize) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        if index == ONLINE_ENTRIES {
            crate::imports::store::add_entries(&tx)?;
        }
        tx.pragma_update(None, "user_version", index as i64 + 1)?;
        tx.commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_links_become_songs() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", "ON").unwrap();
        for sql in &MIGRATIONS[..ONLINE_ENTRIES] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", ONLINE_ENTRIES as i64).unwrap();
        conn.execute_batch(
            "INSERT INTO artists (id, name, key) VALUES (1, 'Low Tide', 'low tide');
             INSERT INTO tracks (id, path, title, artist_id, fingerprint, added_at)
                VALUES (1, 'a', 'One', 1, '', 5), (2, 'b', 'Three', 1, '', 5);
             INSERT INTO playlists (id, name, created_at, updated_at) VALUES (1, 'Mix', 0, 0);
             INSERT INTO playlist_tracks (playlist_id, track_id, position, added_at, source_index)
                VALUES (1, 1, 0, 0, 0), (1, 2, 1, 0, 2);
             INSERT INTO online_songs (id, service, service_id, url, title, artist, added_at, liked_at, track_id)
                VALUES (1, 'youtube', 'abc', 'u', 'Two', 'Low Tide', 7, 70, NULL),
                       (2, 'youtube', 'ABC', 'v', 'Four', NULL, 7, NULL, NULL),
                       (3, 'youtube', 'own', 'w', 'One', NULL, 7, NULL, 1);
             INSERT INTO playlist_gaps (playlist_id, song_id, source_index) VALUES (1, 1, 1), (1, 2, 3);",
        )
        .unwrap();
        run(&mut conn).unwrap();
        let rows: Vec<(String, Option<String>, Option<i64>)> = conn
            .prepare(
                "SELECT t.title, t.service, t.liked_at FROM playlist_tracks p
                 JOIN track_view t ON t.id = p.track_id WHERE p.playlist_id = 1 ORDER BY p.position",
            )
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        let service = Some("youtube".to_string());
        assert_eq!(
            rows,
            [
                ("One".into(), None, None),
                ("Two".into(), service.clone(), Some(70)),
                ("Three".into(), None, None),
                ("Four".into(), service, None),
            ]
        );
        let count = |table: &str| -> i64 {
            conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0)).unwrap()
        };
        assert_eq!((count("tracks"), count("playlist_gaps")), (4, 0));
    }
}
