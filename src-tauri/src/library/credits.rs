//! Tells apart the artists of songs that several people made.
//!
//! Tags and services only give one text, such as "Rival x Cadmium" or
//! "T & Sugah, NCT", and more names are in titles: "Be Gone (feat. Caravn)".
//! Commas and "feat." always separate two artists. "&" may as well be part of
//! a name, so the rest of the library decides: who also appears without the
//! other is an artist of their own. The user can overrule that.
//!
//! The results are kept in `credits` and `album_credits`. Triggers note when
//! songs change, and the next query that needs the artists updates them.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use rusqlite::{params, Connection, OptionalExtension};

use super::{fold, store, UNKNOWN_ARTIST};
use crate::error::Result;

/// How someone is involved in a song.
pub const ARTIST: i64 = 0;
pub const IN_TITLE: i64 = 1;
/// Only named as the artist of the album.
pub const ALBUM: i64 = 2;

/// Names with a comma, by the pieces they would fall into.
const WITH_COMMA: &[&[&str]] = &[
    &["tyler", "the creator"],
    &["earth", "wind & fire"],
    &["crosby", "stills & nash"],
    &["crosby", "stills", "nash & young"],
    &["emerson", "lake & palmer"],
    &["blood", "sweat & tears"],
    &["peter", "paul and mary"],
    &["peter", "paul & mary"],
    &["me", "myself & i"],
];

fn is_strong(word: &str) -> bool {
    matches!(
        word.trim_start_matches(['(', '[']).to_lowercase().as_str(),
        "x" | "×" | "feat" | "feat." | "ft" | "ft." | "featuring" | "vs" | "vs." | "/"
    )
}

fn is_weak(word: &str) -> bool {
    matches!(word.to_lowercase().as_str(), "&" | "+" | "and" | "with")
}

/// The words of `text[within]`, as places in `text`.
fn words(text: &str, within: Range<usize>) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut start = None;
    for (i, c) in text[within.clone()].char_indices() {
        let i = i + within.start;
        match (c.is_whitespace(), start) {
            (true, Some(from)) => {
                found.push(from..i);
                start = None;
            }
            (false, None) => start = Some(i),
            _ => {}
        }
    }
    if let Some(from) = start {
        found.push(from..within.end);
    }
    found
}

/// Cuts a text at every joint that has something on both sides.
fn cut(text: &str, within: Range<usize>, joint: fn(&str) -> bool) -> Vec<Range<usize>> {
    let words = words(text, within);
    let mut parts: Vec<Range<usize>> = Vec::new();
    let mut open: Option<Range<usize>> = None;
    for (i, word) in words.iter().enumerate() {
        if joint(&text[word.clone()]) && open.is_some() && i + 1 < words.len() {
            parts.extend(open.take());
            continue;
        }
        open = Some(open.map_or(word.start, |o| o.start)..word.end);
    }
    parts.extend(open);
    parts
}

/// A name without the brackets that enclosed it.
fn bare(name: &str) -> &str {
    let mut name = name.trim();
    for (open, close) in [('(', ')'), ('[', ']')] {
        let (opened, closed) = (name.matches(open).count(), name.matches(close).count());
        if closed > opened {
            name = name.trim_end_matches(close).trim_end();
        } else if opened > closed {
            name = name.trim_start_matches(open).trim_start();
        }
    }
    name
}

/// Cuts at everything that certainly separates two artists.
fn pieces(text: &str) -> Vec<String> {
    let mut ranges = Vec::new();
    let mut start = 0;
    let mut previous = ' ';
    for (i, c) in text.char_indices() {
        let next = text[i + c.len_utf8()..].chars().next().unwrap_or(' ');
        // Not in "10,000 Maniacs".
        let number = c == ',' && previous.is_ascii_digit() && next.is_ascii_digit();
        if matches!(c, ',' | ';' | '|' | '•') && !number {
            ranges.push(start..i);
            start = i + c.len_utf8();
        }
        previous = c;
    }
    ranges.push(start..text.len());

    let mut parts: Vec<String> = ranges
        .into_iter()
        .flat_map(|range| cut(text, range, is_strong))
        .map(|range| bare(&text[range]).to_string())
        .filter(|part| part.chars().any(char::is_alphanumeric))
        .collect();

    let folded: Vec<String> = parts.iter().map(|p| fold(p)).collect();
    for name in WITH_COMMA {
        if let Some(at) = folded.windows(name.len()).position(|w| w.iter().eq(name.iter())) {
            let whole = parts[at..at + name.len()].join(", ");
            parts.splice(at..at + name.len(), [whole]);
            break;
        }
    }
    parts
}

fn members(piece: &str) -> Vec<String> {
    // Only names from `WITH_COMMA` still have one.
    if piece.contains(", ") {
        return vec![piece.to_string()];
    }
    cut(piece, 0..piece.len(), is_weak).into_iter().map(|r| piece[r].to_string()).collect()
}

/// Where a word of `text` starts that `is` accepts, and where it ends.
fn find_word(text: &str, is: impl Fn(&str) -> bool) -> Option<Range<usize>> {
    words(text, 0..text.len()).into_iter().find(|r| is(&text[r.clone()]))
}

fn is_featuring(word: &str) -> bool {
    matches!(
        word.trim_start_matches(['(', '[']).to_lowercase().as_str(),
        "feat" | "feat." | "ft" | "ft." | "featuring"
    )
}

/// Guests a title names: "Song (feat. A & B) [Remix]" gives "A & B".
fn guests(title: &str) -> Option<&str> {
    let mark = find_word(title, is_featuring)?;
    let bracket = title[mark.clone()].chars().next().filter(|c| matches!(c, '(' | '['));
    let rest = &title[mark.end..];
    let end = match bracket {
        Some('(') => rest.find(')'),
        Some(_) => rest.find(']'),
        None => [" - ", " – ", " (", " [", " |", "┃"].iter().filter_map(|stop| rest.find(stop)).min(),
    };
    let names = rest[..end.unwrap_or(rest.len())].trim();
    (!names.is_empty()).then_some(names)
}

/// "(with A)" in a title. It could also be something else than an artist.
fn company(title: &str) -> Option<&str> {
    let mark = find_word(title, |w| matches!(w.to_lowercase().as_str(), "(with" | "[with"))?;
    let rest = &title[mark.end..];
    let names = rest[..rest.find([')', ']'])?].trim();
    (!names.is_empty()).then_some(names)
}

/// Knows which names belong to artists of their own.
pub struct Splitter {
    known: HashSet<String>,
    /// How often two were named together.
    together: HashMap<String, usize>,
    /// What the user decided: whether a name stands for several artists.
    rules: HashMap<String, bool>,
}

impl Splitter {
    pub fn load(conn: &Connection) -> Result<Self> {
        let rules = conn
            .prepare("SELECT key, split FROM artist_rules")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let songs = conn
            .prepare("SELECT ar.name, t.title FROM tracks t JOIN artists ar ON ar.id = t.artist_id")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<Vec<(String, String)>>>()?;
        Ok(Self::new(rules, &songs))
    }

    fn new(rules: HashMap<String, bool>, songs: &[(String, String)]) -> Self {
        let mut splitter = Self { known: HashSet::new(), together: HashMap::new(), rules };
        let mut open: HashMap<String, Vec<String>> = HashMap::new();
        let mut artists: HashMap<&str, usize> = HashMap::new();
        for (artist, title) in songs {
            *artists.entry(artist).or_default() += 1;
            if let Some(names) = guests(title) {
                *artists.entry(names).or_default() += 1;
            }
        }
        for (text, times) in artists {
            if splitter.rules.get(&fold(text)) == Some(&false) {
                continue;
            }
            for piece in pieces(text) {
                let (key, names) = (fold(&piece), members(&piece));
                if names.len() == 1 {
                    splitter.known.insert(key);
                } else {
                    *splitter.together.entry(key.clone()).or_default() += times;
                    open.insert(key, names);
                }
            }
        }
        // Each pair that is taken apart can settle another one.
        loop {
            let settled: Vec<String> = open
                .iter()
                .filter(|(key, names)| splitter.is_apart(key, names) == Some(true))
                .map(|(key, _)| key.clone())
                .collect();
            if settled.is_empty() {
                return splitter;
            }
            for key in settled {
                let names = open.remove(&key).unwrap_or_default();
                splitter.known.extend(names.iter().map(|n| fold(n)));
            }
        }
    }

    /// Whether these are several artists, if anything speaks for either.
    fn is_apart(&self, key: &str, names: &[String]) -> Option<bool> {
        if let Some(split) = self.rules.get(key) {
            return Some(*split);
        }
        let folded: Vec<String> = names.iter().map(|n| fold(n)).collect();
        if folded.iter().any(|n| n.chars().count() < 2 || n == "friends" || n == "sons") {
            return Some(false);
        }
        if names.len() > 2 {
            return Some(true);
        }
        // "Florence and the Machine", unless the second name is known as well.
        if folded[1].starts_with("the ") || folded[1].starts_with("his ") {
            return Some(self.known.contains(&folded[1]));
        }
        folded.iter().any(|n| self.known.contains(n)).then_some(true)
    }

    fn names(&self, text: &str) -> Vec<String> {
        let whole = text.trim();
        if self.rules.get(&fold(whole)) == Some(&false) {
            return vec![whole.to_string()];
        }
        let mut found: Vec<String> = Vec::new();
        for piece in pieces(text) {
            let names = members(&piece);
            let key = fold(&piece);
            // Two who only ever appear together are one act, but a single song
            // does not tell.
            let apart = names.len() > 1
                && self
                    .is_apart(&key, &names)
                    .unwrap_or_else(|| self.together.get(&key).is_none_or(|times| *times < 2));
            if apart {
                found.extend(names);
            } else {
                found.push(piece);
            }
        }
        if found.is_empty() {
            found.push(whole.to_string());
        }
        found
    }

    /// The artists of a song, and the guests its title names, each once.
    pub fn song(&self, artist: &str, title: &str) -> (Vec<String>, Vec<String>) {
        let mut seen = HashSet::new();
        let mut once = |names: Vec<String>| -> Vec<String> {
            names.into_iter().filter(|name| seen.insert(fold(name))).collect()
        };
        let artists = once(self.names(artist));
        let mut others = guests(title).map(|names| self.names(names)).unwrap_or_default();
        others.extend(
            company(title)
                .map(|names| self.names(names))
                .unwrap_or_default()
                .into_iter()
                .filter(|name| self.known.contains(&fold(name))),
        );
        (artists, once(others))
    }
}

/// Brings the credits up to date if songs changed since the last time.
pub fn ensure(conn: &Connection) -> Result<()> {
    let stale: bool = conn
        .prepare_cached("SELECT EXISTS (SELECT 1 FROM credits_stale)")?
        .query_row([], |r| r.get(0))?;
    if !stale {
        return Ok(());
    }
    // A savepoint also works inside a transaction.
    conn.execute_batch("SAVEPOINT credits")?;
    let done = rebuild(conn);
    conn.execute_batch(match done {
        Ok(()) => "RELEASE credits",
        Err(_) => "ROLLBACK TO credits; RELEASE credits",
    })?;
    done
}

/// Only writes what is different, as most songs stay as they are.
fn rebuild(conn: &Connection) -> Result<()> {
    let splitter = Splitter::load(conn)?;
    let mut ids: HashMap<String, i64> = conn
        .prepare("SELECT key, id FROM artists")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut id_of = |name: &str| -> Result<i64> {
        let key = fold(name);
        if let Some(id) = ids.get(&key) {
            return Ok(*id);
        }
        let id = store::artist_id(conn, name)?;
        ids.insert(key, id);
        Ok(id)
    };

    let albums: Vec<(i64, String)> = conn
        .prepare("SELECT al.id, ar.name FROM albums al JOIN artists ar ON ar.id = al.artist_id")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut owners: HashMap<i64, Vec<i64>> = HashMap::new();
    conn.execute("DELETE FROM album_credits", [])?;
    let mut insert = conn
        .prepare("INSERT OR IGNORE INTO album_credits (album_id, artist_id, position) VALUES (?, ?, ?)")?;
    for (album, artist) in albums {
        for (position, name) in splitter.names(&artist).iter().enumerate() {
            let id = id_of(name)?;
            insert.execute(params![album, id, position as i64])?;
            owners.entry(album).or_default().push(id);
        }
    }

    let mut old: HashMap<i64, Vec<(i64, i64)>> = HashMap::new();
    let mut stmt = conn.prepare("SELECT track_id, artist_id, role FROM credits ORDER BY track_id, position")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        old.entry(row.get(0)?).or_default().push((row.get(1)?, row.get(2)?));
    }
    drop(rows);

    let mut songs = conn.prepare(
        "SELECT t.id, ar.name, t.title, t.album_id FROM tracks t JOIN artists ar ON ar.id = t.artist_id",
    )?;
    let songs = songs
        .query_map([], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, Option<i64>>(3)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut clear = conn.prepare("DELETE FROM credits WHERE track_id = ?")?;
    let mut insert =
        conn.prepare("INSERT INTO credits (track_id, artist_id, position, role) VALUES (?, ?, ?, ?)")?;
    for (track, artist, title, album) in songs {
        let (artists, guests) = splitter.song(&artist, &title);
        let mut credits: Vec<(i64, i64)> = Vec::new();
        for (names, role) in [(artists, ARTIST), (guests, IN_TITLE)] {
            for name in names {
                credits.push((id_of(&name)?, role));
            }
        }
        for owner in album.and_then(|id| owners.get(&id)).into_iter().flatten() {
            if !credits.iter().any(|(id, _)| id == owner) {
                credits.push((*owner, ALBUM));
            }
        }
        if old.get(&track) == Some(&credits) {
            continue;
        }
        clear.execute([track])?;
        for (position, (artist, role)) in credits.iter().enumerate() {
            insert.execute(params![track, artist, position as i64, role])?;
        }
    }
    conn.execute("DELETE FROM credits_stale", [])?;
    Ok(())
}

/// Lets the user say whether a name stands for several artists.
/// Returns the first of them, or the one artist it is.
pub fn set_split(conn: &Connection, artist: i64, split: bool) -> Result<Option<i64>> {
    let Some(name) = conn
        .query_row("SELECT name FROM artists WHERE id = ?", [artist], |r| r.get::<_, String>(0))
        .optional()?
    else {
        return Ok(None);
    };
    conn.execute(
        "INSERT INTO artist_rules (key, split) VALUES (?1, ?2)
         ON CONFLICT (key) DO UPDATE SET split = excluded.split",
        params![fold(&name), split],
    )?;
    conn.execute("INSERT OR IGNORE INTO credits_stale (id) VALUES (1)", [])?;
    ensure(conn)?;
    let first = Splitter::load(conn)?.names(&name).into_iter().next().unwrap_or(name);
    Ok(Some(store::artist_id(conn, &first)?))
}

/// Whether a name could stand for several artists.
pub fn is_divisible(name: &str) -> bool {
    name != UNKNOWN_ARTIST && pieces(name).iter().map(|p| members(p).len()).sum::<usize>() > 1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn splitter(songs: &[(&str, &str)], rules: &[(&str, bool)]) -> Splitter {
        let songs: Vec<_> = songs.iter().map(|(a, t)| (a.to_string(), t.to_string())).collect();
        Splitter::new(rules.iter().map(|(k, v)| (k.to_string(), *v)).collect(), &songs)
    }

    #[test]
    fn tells_artists_apart() {
        let s = splitter(
            &[
                ("Raptures", "One"),
                ("Raptures & SOXX", "Two"),
                ("SOXX & Nori", "Three"),
                ("T & Sugah", "Four"),
                ("Raven & Kreyn", "Five"),
                ("Raven & Kreyn", "Six"),
                ("XAVI & GI", "Seven"),
            ],
            &[],
        );
        for (text, names) in [
            ("Rival x Cadmium", vec!["Rival", "Cadmium"]),
            ("Lost Sky X ANGELPLAYA X Chris Linton", vec!["Lost Sky", "ANGELPLAYA", "Chris Linton"]),
            ("Raptures & Sam Ourt (ft. Halvorsen)", vec!["Raptures", "Sam Ourt", "Halvorsen"]),
            ("SOXX & Nori", vec!["SOXX", "Nori"]),
            ("T & Sugah|Ayve", vec!["T & Sugah", "Ayve"]),
            ("Raven & Kreyn, KDH", vec!["Raven & Kreyn", "KDH"]),
            ("XAVI & GI", vec!["XAVI", "GI"]),
            ("NCS & Friends", vec!["NCS & Friends"]),
            ("Florence + The Machine", vec!["Florence + The Machine"]),
            ("Tyler, The Creator, Kali Uchis", vec!["Tyler, The Creator", "Kali Uchis"]),
            ("Earth, Wind & Fire", vec!["Earth, Wind & Fire"]),
            ("10,000 Maniacs", vec!["10,000 Maniacs"]),
            ("AC/DC", vec!["AC/DC"]),
            ("X", vec!["X"]),
            ("Malcolm X", vec!["Malcolm X"]),
            ("zxnc. & DARKANASE & NTPV", vec!["zxnc.", "DARKANASE", "NTPV"]),
        ] {
            assert_eq!(s.names(text), names, "{text}");
        }
    }

    #[test]
    fn finds_guests_in_titles() {
        let s = splitter(&[("CRVN", "a"), ("Fred V", "b")], &[]);
        for (artist, title, guests) in [
            ("Rival", "Be Gone (feat. Caravn) [NCS Release]", vec!["Caravn"]),
            ("Rival", "Sober (Feat. Fred V & Immy Odon)", vec!["Fred V", "Immy Odon"]),
            ("Rival", "Lonely Way ft. Caravn - Lyric Video", vec!["Caravn"]),
            ("Rival", "Nobody Around (With CRVN)", vec!["CRVN"]),
            ("Rival", "Dancing (With Myself)", vec![]),
            ("Rival, Caravn", "Be Gone (feat. Caravn)", vec![]),
            ("Rival", "Ft. Lauderdale", vec!["Lauderdale"]),
            ("Rival", "The Feat", vec![]),
        ] {
            assert_eq!(s.song(artist, title).1, guests, "{title}");
        }
    }

    #[test]
    fn the_user_can_overrule() {
        let songs = [("Tobu", "a"), ("Tobu & Itro", "b"), ("Big, Bad", "c"), ("Ann & Bob", "d"), ("Ann & Bob", "e")];
        let s = splitter(&songs, &[("tobu & itro", false), ("big, bad", false), ("ann & bob", true)]);
        assert_eq!(s.names("Tobu & Itro"), ["Tobu & Itro"]);
        assert_eq!(s.names("Big, Bad"), ["Big, Bad"]);
        assert_eq!(s.names("Ann & Bob"), ["Ann", "Bob"]);
    }

    #[test]
    fn credits_follow_the_library() {
        let db = crate::db::Db::in_memory();
        let conn = db.lock();
        let add = |title: &str, artist: &str, album: Option<&str>| {
            let meta = crate::library::metadata::Metadata {
                title: title.into(),
                artist: Some(artist.into()),
                album: album.map(Into::into),
                album_artist: album.map(|_| "Label".into()),
                ..Default::default()
            };
            store::insert(
                &conn,
                &store::FileRecord {
                    path: title.into(),
                    managed: false,
                    fingerprint: title.into(),
                    file_size: 0,
                    modified_at: 0,
                    meta,
                    artwork_id: None,
                },
            )
            .unwrap()
        };
        let one = add("One", "Tobu & Itro", Some("Mix"));
        add("Two", "Tobu & Itro", None);
        let names = |track: i64| -> Vec<String> {
            ensure(&conn).unwrap();
            conn.prepare(
                "SELECT ar.name FROM credits c JOIN artists ar ON ar.id = c.artist_id
                 WHERE c.track_id = ? ORDER BY c.position",
            )
            .unwrap()
            .query_map([track], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
        };
        assert_eq!(names(one), ["Tobu & Itro", "Label"]);
        // A song by one of them shows that they are two.
        add("Three", "Itro", None);
        assert_eq!(names(one), ["Tobu", "Itro", "Label"]);
        store::prune(&conn).unwrap();
        assert_eq!(names(one), ["Tobu", "Itro", "Label"]);
        let pair: i64 = conn.query_row("SELECT artist_id FROM tracks WHERE id = ?", [one], |r| r.get(0)).unwrap();
        assert_eq!(set_split(&conn, pair, false).unwrap(), Some(pair));
        assert_eq!(names(one), ["Tobu & Itro", "Label"]);
        set_split(&conn, pair, true).unwrap();
        assert_eq!(names(one), ["Tobu", "Itro", "Label"]);
    }
}
