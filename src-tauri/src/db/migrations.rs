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
];

pub fn run(conn: &mut Connection) -> Result<()> {
    let current: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    let latest = MIGRATIONS.len() as i64;
    if current > latest {
        return Err(Error::msg(
            "This library was created by a newer version of Audify. Please update the app.",
        ));
    }
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(current as usize) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", index as i64 + 1)?;
        tx.commit()?;
        log::info!("database migrated to version {}", index + 1);
    }
    Ok(())
}
