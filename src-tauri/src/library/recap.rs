//! The yearly look back, worked out from the listening history on this PC.

use std::collections::{HashMap, HashSet};

use rusqlite::{params, Connection};
use serde::Serialize;

use super::{credits::Splitter, fold};
use crate::error::Result;

/// How many songs, artists, albums and genres are listed.
const TOP: usize = 5;
/// How many songs the playlist of the year gets.
const PLAYLIST: usize = 100;

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Top {
    pub name: String,
    /// The artist of a song or album.
    pub by: Option<String>,
    pub artwork: Option<String>,
    pub plays: i64,
    pub seconds: f64,
    /// Songs only, while they are in the library.
    pub track_id: Option<i64>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Day {
    /// Such as "2026-12-25".
    pub date: String,
    pub seconds: f64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Repeated {
    pub date: String,
    pub title: String,
    pub artist: String,
    pub plays: i64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Streak {
    pub days: i64,
    pub from: String,
    pub to: String,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recap {
    pub year: i32,
    pub seconds: f64,
    pub plays: i64,
    pub songs: usize,
    pub artists: usize,
    pub days: usize,
    pub top_songs: Vec<Top>,
    pub top_artists: Vec<Top>,
    pub top_albums: Vec<Top>,
    pub top_genres: Vec<Top>,
    /// Seconds by month and by hour of the day.
    pub months: [f64; 12],
    pub hours: [f64; 24],
    pub busiest: Option<Day>,
    pub first: Option<Repeated>,
    pub repeated: Option<Repeated>,
    pub streak: Option<Streak>,
    /// Artists never heard in an earlier year. Only known if there is one.
    pub new_artists: Option<usize>,
    /// The most played songs that are still in the library.
    pub playlist: Vec<i64>,
}

struct Play {
    track: Option<i64>,
    title: String,
    artist: String,
    album: Option<String>,
    genre: Option<String>,
    artwork: Option<String>,
    seconds: f64,
    /// Local time.
    date: String,
    day: i64,
    month: usize,
    hour: usize,
}

/// The years there is something to tell about, newest first.
pub fn years(conn: &Connection) -> Result<Vec<i32>> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT CAST(strftime('%Y', started_at / 1000, 'unixepoch', 'localtime') AS INTEGER) AS year
         FROM plays ORDER BY year DESC",
    )?;
    let years = stmt.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    Ok(years)
}

fn plays(conn: &Connection, year: i32) -> Result<Vec<Play>> {
    let mut stmt = conn.prepare(
        "SELECT track_id, title, artist, album, genre, artwork, seconds,
                strftime('%Y-%m-%d', t), CAST(julianday(date(t)) + 0.5 AS INTEGER),
                CAST(strftime('%m', t) AS INTEGER), CAST(strftime('%H', t) AS INTEGER)
         FROM (SELECT *, datetime(started_at / 1000, 'unixepoch', 'localtime') AS t FROM plays
               WHERE started_at >= 1000 * unixepoch(?1 || '-01-01', 'utc')
                 AND started_at < 1000 * unixepoch(?2 || '-01-01', 'utc'))
         ORDER BY started_at, id",
    )?;
    let rows = stmt.query_map(params![format!("{year:04}"), format!("{:04}", year + 1)], |r| {
        Ok(Play {
            track: r.get(0)?,
            title: r.get(1)?,
            artist: r.get(2)?,
            album: r.get(3)?,
            genre: r.get(4)?,
            artwork: r.get(5)?,
            seconds: r.get(6)?,
            date: r.get(7)?,
            day: r.get(8)?,
            month: r.get::<_, u32>(9)? as usize,
            hour: r.get::<_, u32>(10)? as usize,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Counts what was played, most plays first and then most time.
#[derive(Default)]
struct Chart(HashMap<String, Top>);

impl Chart {
    fn add(&mut self, key: String, play: &Play, name: &str, by: Option<&str>) {
        let top = self.0.entry(key).or_insert_with(|| Top {
            name: name.into(),
            by: by.map(Into::into),
            ..Default::default()
        });
        top.plays += 1;
        top.seconds += play.seconds;
        // The latest play knows best where the song and its cover are now.
        top.track_id = play.track.or(top.track_id);
        if play.artwork.is_some() {
            top.artwork.clone_from(&play.artwork);
        }
    }

    fn sorted(self) -> Vec<Top> {
        let mut all: Vec<Top> = self.0.into_values().collect();
        all.sort_by(|a, b| {
            b.plays
                .cmp(&a.plays)
                .then(b.seconds.total_cmp(&a.seconds))
                .then_with(|| a.name.cmp(&b.name))
        });
        all
    }
}

fn first(mut all: Vec<Top>) -> Vec<Top> {
    all.truncate(TOP);
    all
}

pub fn recap(conn: &Connection, year: i32) -> Result<Recap> {
    let plays = plays(conn, year)?;
    let splitter = Splitter::load(conn)?;
    let mut recap = Recap { year, plays: plays.len() as i64, ..Default::default() };
    let (mut songs, mut artists) = (Chart::default(), Chart::default());
    let (mut albums, mut genres) = (Chart::default(), Chart::default());
    let mut days: Vec<(i64, Day)> = Vec::new();
    let mut per_day: HashMap<(i64, String), i64> = HashMap::new();

    for play in &plays {
        recap.seconds += play.seconds;
        recap.months[play.month - 1] += play.seconds;
        recap.hours[play.hour] += play.seconds;
        match days.last_mut() {
            Some((day, total)) if *day == play.day => total.seconds += play.seconds,
            _ => days.push((play.day, Day { date: play.date.clone(), seconds: play.seconds })),
        }
        let artist = fold(&play.artist);
        // The same song may have been replaced by another file since.
        let song = format!("{}\n{artist}", fold(&play.title));
        songs.add(song.clone(), play, &play.title, Some(&play.artist));
        for name in names(&splitter, &play.artist, &play.title) {
            artists.add(fold(&name), play, &name, None);
        }
        if let Some(album) = play.album.as_deref().filter(|a| !a.is_empty()) {
            albums.add(format!("{}\n{artist}", fold(album)), play, album, Some(&play.artist));
        }
        if let Some(genre) = play.genre.as_deref().filter(|g| !g.is_empty()) {
            genres.add(fold(genre), play, genre, None);
        }

        let times = per_day.entry((play.day, song)).or_default();
        *times += 1;
        if *times > recap.repeated.as_ref().map_or(1, |r| r.plays) {
            recap.repeated = Some(Repeated {
                date: play.date.clone(),
                title: play.title.clone(),
                artist: play.artist.clone(),
                plays: *times,
            });
        }
    }

    recap.first = plays.first().map(|p| Repeated {
        date: p.date.clone(),
        title: p.title.clone(),
        artist: p.artist.clone(),
        plays: 1,
    });
    recap.streak = longest_streak(&days);
    recap.days = days.len();
    recap.busiest =
        days.into_iter().map(|(_, day)| day).max_by(|a, b| a.seconds.total_cmp(&b.seconds));
    recap.new_artists = new_artists(conn, year, &artists, &splitter)?;

    let songs = songs.sorted();
    recap.songs = songs.len();
    recap.artists = artists.0.len();
    recap.playlist = playlist(conn, &songs)?;
    recap.top_songs = first(songs);
    recap.top_artists = first(artists.sorted());
    recap.top_albums = first(albums.sorted());
    recap.top_genres = first(genres.sorted());
    Ok(recap)
}

/// The most days in a row with music. A single day is no streak.
fn longest_streak(days: &[(i64, Day)]) -> Option<Streak> {
    let mut best: Option<(usize, usize)> = None;
    let mut start = 0;
    for i in 1..days.len() {
        if days[i].0 != days[i - 1].0 + 1 {
            start = i;
        } else if best.is_none_or(|(from, to)| i - start > to - from) {
            best = Some((start, i));
        }
    }
    best.map(|(from, to)| Streak {
        days: (to - from + 1) as i64,
        from: days[from].1.date.clone(),
        to: days[to].1.date.clone(),
    })
}

/// Everyone who made a song, guests included.
fn names(splitter: &Splitter, artist: &str, title: &str) -> Vec<String> {
    let (mut names, guests) = splitter.song(artist, title);
    names.extend(guests);
    names.retain(|name| name != super::UNKNOWN_ARTIST);
    names
}

fn new_artists(
    conn: &Connection,
    year: i32,
    heard: &Chart,
    splitter: &Splitter,
) -> Result<Option<usize>> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT artist, title FROM plays WHERE started_at < 1000 * unixepoch(?1 || '-01-01', 'utc')",
    )?;
    let mut earlier: HashSet<String> = HashSet::new();
    let mut rows = stmt.query([format!("{year:04}")])?;
    while let Some(row) = rows.next()? {
        let (artist, title): (String, String) = (row.get(0)?, row.get(1)?);
        earlier.extend(names(splitter, &artist, &title).iter().map(|n| fold(n)));
    }
    Ok((!earlier.is_empty()).then(|| heard.0.keys().filter(|a| !earlier.contains(*a)).count()))
}

fn playlist(conn: &Connection, songs: &[Top]) -> Result<Vec<i64>> {
    let mut exists = conn.prepare("SELECT EXISTS(SELECT 1 FROM tracks WHERE id = ?)")?;
    let mut ids = Vec::new();
    for id in songs.iter().filter_map(|song| song.track_id) {
        if ids.len() == PLAYLIST {
            break;
        }
        if exists.query_row([id], |r| r.get(0))? && !ids.contains(&id) {
            ids.push(id);
        }
    }
    Ok(ids)
}

/// Notes that a song counts as played, and returns its place in the history.
/// Its name and cover are kept as they are now, so the look back survives when
/// the song leaves the library.
pub fn start_play(conn: &Connection, track: i64, started_at: i64, seconds: f64) -> Result<i64> {
    conn.prepare_cached(
        "INSERT INTO plays (track_id, title, artist, album, genre, artwork, started_at, seconds)
         SELECT id, title, artist, album, genre, art_id, ?2, ?3 FROM track_view WHERE id = ?1",
    )?
    .execute(params![track, started_at, seconds])?;
    let play = conn.last_insert_rowid();
    conn.execute(
        "UPDATE tracks SET play_count = play_count + 1, last_played_at = ? WHERE id = ?",
        [started_at, track],
    )?;
    Ok(play)
}

pub fn set_listened(conn: &Connection, play: i64, seconds: f64) -> Result<()> {
    conn.prepare_cached("UPDATE plays SET seconds = ? WHERE id = ?")?
        .execute(params![seconds, play])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    /// Local time, like everything the user sees.
    fn play(conn: &Connection, title: &str, artist: &str, at: &str, seconds: f64) {
        conn.execute(
            "INSERT INTO plays (title, artist, album, genre, started_at, seconds)
             VALUES (?, ?, 'Album', 'Ambient', 1000 * unixepoch(?, 'utc'), ?)",
            params![title, artist, at, seconds],
        )
        .unwrap();
    }

    #[test]
    fn looks_back_on_a_year() {
        let db = Db::in_memory();
        let conn = db.lock();
        play(&conn, "Old", "Before", "2025-12-31 23:59:59", 500.0);
        play(&conn, "Waves", "Low Tide", "2026-01-01 00:00:00", 100.0);
        play(&conn, "waves", "low tide", "2026-01-02 08:00:00", 100.0);
        play(&conn, "Waves", "Low Tide", "2026-01-02 09:00:00", 60.0);
        play(&conn, "Stone", "Before", "2026-01-03 22:00:00", 200.0);
        play(&conn, "Stone", "Before", "2026-12-31 23:00:00", 40.0);
        play(&conn, "New", "Later", "2027-01-01 00:00:00", 10.0);

        assert_eq!(years(&conn).unwrap(), [2027, 2026, 2025]);
        let recap = recap(&conn, 2026).unwrap();
        assert_eq!((recap.plays, recap.songs, recap.artists, recap.days), (5, 2, 2, 4));
        assert_eq!(recap.seconds, 500.0);
        assert_eq!((recap.months[0], recap.months[11]), (460.0, 40.0));
        assert_eq!((recap.hours[0], recap.hours[8], recap.hours[23]), (100.0, 100.0, 40.0));
        let top = &recap.top_songs[0];
        assert_eq!((top.name.as_str(), top.plays, top.seconds), ("Waves", 3, 260.0));
        assert_eq!(recap.top_genres[0].plays, 5);
        assert_eq!(recap.busiest.unwrap().date, "2026-01-03");
        assert_eq!(recap.first.unwrap().date, "2026-01-01");
        let repeated = recap.repeated.unwrap();
        assert_eq!((repeated.date.as_str(), repeated.plays), ("2026-01-02", 2));
        let streak = recap.streak.unwrap();
        assert_eq!((streak.days, streak.from.as_str(), streak.to.as_str()), (3, "2026-01-01", "2026-01-03"));
        assert_eq!(recap.new_artists, Some(1));
        assert!(recap.playlist.is_empty());
    }

    #[test]
    fn a_year_without_music_is_empty() {
        let db = Db::in_memory();
        let recap = recap(&db.lock(), 2026).unwrap();
        assert_eq!((recap.plays, recap.new_artists), (0, None));
        assert!(recap.streak.is_none() && recap.busiest.is_none());
    }

    #[test]
    fn plays_outlive_their_song() {
        let db = Db::in_memory();
        let conn = db.lock();
        conn.execute_batch(
            "INSERT INTO artists (id, name, key) VALUES (1, 'Low Tide', 'low tide');
             INSERT INTO tracks (id, path, title, artist_id, fingerprint, added_at)
                VALUES (7, 'a', 'Waves', 1, '', 5);",
        )
        .unwrap();
        let id = start_play(&conn, 7, crate::db::now_ms(), 10.0).unwrap();
        set_listened(&conn, id, 95.5).unwrap();
        let year = years(&conn).unwrap()[0];
        assert_eq!(recap(&conn, year).unwrap().playlist, [7]);
        conn.execute("DELETE FROM tracks", []).unwrap();
        let after = recap(&conn, year).unwrap();
        assert_eq!((after.seconds, after.top_songs[0].track_id), (95.5, None));
        assert_eq!(after.top_songs[0].by.as_deref(), Some("Low Tide"));
    }
}
