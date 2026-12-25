//! Finds the song in the library that an online song refers to, by comparing
//! title, artist and length.

use std::collections::{BTreeSet, HashMap, HashSet};

use rusqlite::Connection;
use serde::Serialize;

use crate::error::Result;
use crate::library::{fold, UNKNOWN_ARTIST};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Level {
    /// Probably the song, but the user should have a look.
    Check,
    /// Title, artist and length agree.
    Good,
}

const GOOD: f64 = 0.9;
const CHECK: f64 = 0.7;

struct Song {
    id: i64,
    title: Title,
    artists: Vec<String>,
    duration: f64,
}

/// Everything in the library that can be played, prepared for comparing.
pub struct Library {
    songs: Vec<Song>,
    by_title: HashMap<String, Vec<usize>>,
    by_artist: HashMap<String, Vec<usize>>,
}

/// A title without remarks, and separately the version it names.
#[derive(Debug, PartialEq)]
struct Title {
    base: String,
    versions: BTreeSet<String>,
}

/// Says nothing about which recording it is.
const REMARKS: &[&str] = &[
    "remaster", "remastered", "official", "video", "audio", "lyric", "lyrics", "visualizer",
    "visualiser", "explicit", "clean", "deluxe", "bonus", "original", "album", "single", "stereo",
    "mono", "hd", "hq", "4k", "version",
];
/// Makes it a different recording.
const VERSIONS: &[&str] = &[
    "live", "remix", "mix", "acoustic", "instrumental", "demo", "edit", "karaoke", "cover",
    "slowed", "sped", "reprise", "extended", "nightcore", "rework", "dub", "unplugged", "session",
];

fn words(text: &str) -> Vec<String> {
    fold(text)
        .replace('&', " and ")
        .replace(['\'', '’', '`'], "")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(String::from)
        .collect()
}

fn is_guest(words: &[String]) -> bool {
    words.first().is_some_and(|w| ["feat", "ft", "featuring", "with"].contains(&w.as_str()))
}

impl Title {
    fn new(text: &str) -> Self {
        let mut main = String::new();
        let mut extras = Vec::new();
        // Take out everything in brackets.
        let (mut depth, mut inside) = (0, String::new());
        for c in text.chars() {
            match c {
                '(' | '[' => depth += 1,
                ')' | ']' if depth > 0 => {
                    depth -= 1;
                    if depth == 0 {
                        extras.push(std::mem::take(&mut inside));
                        main.push(' ');
                    }
                }
                _ if depth > 0 => inside.push(c),
                _ => main.push(c),
            }
        }
        main.push_str(&inside);
        // "Song - Remastered 2011" says the same as "Song (Remastered 2011)".
        if let Some((start, end)) = main.clone().rsplit_once(" - ") {
            let end_words = words(end);
            if is_guest(&end_words)
                || end_words.iter().any(|w| {
                    REMARKS.contains(&w.as_str()) || VERSIONS.contains(&w.as_str())
                })
            {
                extras.push(end.to_string());
                main = start.to_string();
            }
        }

        let mut base = words(&main);
        if let Some(i) = base.iter().position(|w| ["feat", "ft", "featuring"].contains(&w.as_str())) {
            if i > 0 {
                base.truncate(i);
            }
        }
        let mut versions = BTreeSet::new();
        for extra in extras {
            let extra = words(&extra);
            if is_guest(&extra) {
                continue;
            }
            if extra.iter().any(|w| VERSIONS.contains(&w.as_str())) {
                // "Live at Wembley" and "Live 1986" are both just live, but
                // remixes by different people are different songs.
                if extra.iter().any(|w| w == "live" || w == "unplugged") {
                    versions.insert("live".into());
                } else {
                    let name: Vec<_> = extra
                        .into_iter()
                        .filter(|w| !REMARKS.contains(&w.as_str()))
                        .collect();
                    // "Original Mix" is simply the song.
                    if name != ["mix"] {
                        versions.insert(name.join(" "));
                    }
                }
            } else if !extra.iter().any(|w| REMARKS.contains(&w.as_str())) {
                // A real part of the title, such as "(I Can't Get No) Satisfaction".
                base.extend(extra);
            }
        }
        Self { base: base.join(" "), versions }
    }

    /// Word order does not matter, as bracketed parts move to the end.
    fn key(&self) -> String {
        let mut words: Vec<&str> = self.base.split(' ').collect();
        words.sort_unstable();
        words.join(" ")
    }
}

/// Everyone named in an artist field, one by one.
fn artists(text: &str) -> Vec<String> {
    let mut text = format!(" {} ", fold(text));
    for joint in [" feat. ", " feat ", " ft. ", " ft ", " featuring ", " & ", " x ", " vs. ", " and ", ";", "/"] {
        text = text.replace(joint, ",");
    }
    let mut names: Vec<String> = text
        .split(',')
        .map(|name| {
            let name = words(name).join(" ");
            name.strip_prefix("the ").map(String::from).unwrap_or(name)
        })
        .filter(|name| !name.is_empty())
        .collect();
    names.dedup();
    names
}

/// How alike two texts are, from 0 to 1, by the letter pairs they share.
fn likeness(a: &str, b: &str) -> f64 {
    if a == b {
        return 1.0;
    }
    let pairs = |text: &str| -> Vec<(char, char)> {
        let letters: Vec<char> = text.chars().collect();
        letters.windows(2).map(|w| (w[0], w[1])).collect()
    };
    let (a, mut b) = (pairs(a), pairs(b));
    let total = a.len() + b.len();
    if total == 0 {
        return 0.0;
    }
    let shared = a
        .iter()
        .filter(|pair| b.iter().position(|other| other == *pair).map(|i| b.swap_remove(i)).is_some())
        .count();
    2.0 * shared as f64 / total as f64
}

impl Library {
    pub fn load(conn: &Connection) -> Result<Self> {
        let mut stmt = conn.prepare(
            "SELECT t.id, t.title, ar.name, t.duration FROM tracks t
             JOIN artists ar ON ar.id = t.artist_id WHERE t.missing = 0 AND t.online_id IS NULL",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get(3)?))
        })?;
        let mut library =
            Self { songs: vec![], by_title: HashMap::new(), by_artist: HashMap::new() };
        for row in rows {
            let (id, title, artist, duration) = row?;
            let title = Title::new(&title);
            let artists = if artist == UNKNOWN_ARTIST { vec![] } else { artists(&artist) };
            let index = library.songs.len();
            library.by_title.entry(title.key()).or_default().push(index);
            for artist in &artists {
                library.by_artist.entry(artist.clone()).or_default().push(index);
            }
            library.songs.push(Song { id, title, artists, duration });
        }
        Ok(library)
    }

    /// Finds a song that a service describes in its own way.
    pub fn find_online(
        &self,
        service: &str,
        title: &str,
        artist: Option<&str>,
        duration: Option<f64>,
    ) -> Option<(i64, Level)> {
        let found = self.find(title, artist, duration);
        if service != "soundcloud" || matches!(found, Some((_, Level::Good))) {
            return found;
        }
        // Tracks are often called "Artist - Title" and uploaded by someone else.
        let split = title
            .split_once(" - ")
            .and_then(|(artist, title)| self.find(title, Some(artist), duration));
        match split {
            Some((_, Level::Good)) => split,
            _ => found.or(split),
        }
    }

    pub fn find(
        &self,
        title: &str,
        artist: Option<&str>,
        duration: Option<f64>,
    ) -> Option<(i64, Level)> {
        let title = Title::new(title);
        let artists = artist.map(artists).unwrap_or_default();
        let mut candidates: HashSet<usize> = HashSet::new();
        candidates.extend(self.by_title.get(&title.key()).into_iter().flatten());
        for artist in &artists {
            candidates.extend(self.by_artist.get(artist).into_iter().flatten());
        }
        let duration = duration.filter(|d| *d > 0.0);
        let (score, song) = candidates
            .into_iter()
            .map(|i| (score(&self.songs[i], &title, &artists, duration), &self.songs[i]))
            // With equal scores the older entry wins, so results are repeatable.
            .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.id.cmp(&a.1.id)))?;
        let level = match score {
            s if s >= GOOD => Level::Good,
            s if s >= CHECK => Level::Check,
            _ => return None,
        };
        Some((song.id, level))
    }
}

fn score(song: &Song, title: &Title, artists: &[String], duration: Option<f64>) -> f64 {
    let same_words = song.title.key() == title.key();
    let title_score = if same_words { 1.0 } else { likeness(&song.title.base, &title.base) };
    // Songs by the same artist can have similar names; be strict about it.
    if title_score < 0.75 {
        return 0.0;
    }
    let artist_score = if song.artists.is_empty() || artists.is_empty() {
        0.5
    } else {
        let mut best: f64 = 0.0;
        for a in &song.artists {
            for b in artists {
                best = best.max(likeness(a, b));
            }
        }
        best
    };
    let mut score = match duration.filter(|_| song.duration > 0.0) {
        Some(duration) => {
            let apart = (song.duration - duration).abs();
            let length_score = match apart {
                a if a <= 3.0 => 1.0,
                a if a <= 6.0 => 0.7,
                a if a <= 12.0 => 0.3,
                _ => 0.0,
            };
            let score = 0.5 * title_score + 0.3 * artist_score + 0.2 * length_score;
            // The same name and artist are still worth showing to the user.
            if apart > 12.0 { score * 0.92 } else { score }
        }
        None => 0.6 * title_score + 0.4 * artist_score,
    };
    if song.title.versions != title.versions {
        score *= 0.85;
    }
    score
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library(songs: &[(&str, &str, f64)]) -> Library {
        let db = crate::db::Db::in_memory();
        let conn = db.lock();
        for (i, (title, artist, duration)) in songs.iter().enumerate() {
            let key = fold(artist);
            conn.execute("INSERT OR IGNORE INTO artists (name, key) VALUES (?, ?)", [*artist, &key])
                .unwrap();
            conn.execute(
                "INSERT INTO tracks (id, path, title, artist_id, duration, fingerprint, added_at)
                 VALUES (?, ?, ?, (SELECT id FROM artists WHERE key = ?), ?, '', 0)",
                rusqlite::params![i as i64 + 1, format!("{i}"), title, key, duration],
            )
            .unwrap();
        }
        Library::load(&conn).unwrap()
    }

    #[test]
    fn same_song_written_differently() {
        let l = library(&[
            ("Déjà Vu", "Beyoncé", 240.0),
            ("Satisfaction (I Can't Get No)", "The Rolling Stones", 222.0),
            ("Tides", "North & South", 200.0),
        ]);
        let good = |id| Some((id, Level::Good));
        assert_eq!(l.find("Deja Vu (feat. JAY-Z)", Some("Beyonce, JAY-Z"), Some(241.0)), good(1));
        assert_eq!(
            l.find("(I Can't Get No) Satisfaction - Remastered 2002", Some("Rolling Stones"), Some(223.0)),
            good(2)
        );
        assert_eq!(l.find("Tides (Official Video)", Some("North and South"), None), good(3));
    }

    #[test]
    fn other_versions_need_a_look_and_other_songs_do_not_match() {
        let l = library(&[
            ("Harbour", "Low Tide", 200.0),
            ("Glass (Anna Remix)", "Low Tide", 300.0),
            ("Winter Light", "Low Tide", 180.0),
        ]);
        let check = |id| Some((id, Level::Check));
        assert_eq!(l.find("Harbour - Live at the Pier", Some("Low Tide"), Some(200.0)), check(1));
        assert_eq!(l.find("Harbour", Some("Low Tide"), Some(260.0)), check(1));
        assert_eq!(l.find("Glass (Ben Remix)", Some("Low Tide"), Some(300.0)), check(2));
        // A cover by someone else, and a different song by the same artist.
        assert_eq!(l.find("Harbour", Some("Someone Else"), Some(190.0)), None);
        assert_eq!(l.find("Summer Night", Some("Low Tide"), Some(180.0)), None);
        assert_eq!(l.find("Harbour", None, None), check(1));
        let uploaded = |service| l.find_online(service, "Low Tide - Harbour", Some("Some Label"), Some(200.0));
        assert_eq!(uploaded("soundcloud"), Some((1, Level::Good)));
        assert_eq!(uploaded("spotify"), None);
    }

    #[test]
    fn titles_are_taken_apart() {
        let t = Title::new("Song (Radio Edit) [Explicit] ft. Someone");
        assert_eq!(t.base, "song");
        assert_eq!(t.versions, BTreeSet::from(["radio edit".to_string()]));
        assert_eq!(Title::new("Song (Original Mix)").versions, BTreeSet::new());
        assert_eq!(Title::new("Up - Down").base, "up down");
        assert_eq!(Title::new("Half (open").base, "half open");
    }
}
