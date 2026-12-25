//! Playlists and songs that other players keep as ordinary files: the Music
//! folder with its playlist files, and the library that iTunes exports.
//! Nothing is read before the user picks a player and starts the scan.

use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

use serde::Serialize;
use url::Url;
use walkdir::WalkDir;

use super::markup::{self, Piece};
use super::places;
use crate::error::{Error, Result};
use crate::library::is_audio_file;
use crate::library::import::{display_path, file_name};

const PLAYLISTS: [&str; 7] = ["m3u", "m3u8", "pls", "wpl", "zpl", "xspf", "asx"];
const LARGEST_PLAYLIST: u64 = 20 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Player {
    /// Media Player and Windows Media Player, which share the Music folder.
    #[serde(rename = "mediaPlayer")]
    Windows,
    Itunes,
    /// Any other player: a folder or playlist file chosen by the user.
    Other,
}

impl Player {
    pub fn key(self) -> &'static str {
        match self {
            Self::Windows => "mediaPlayer",
            Self::Itunes => "itunes",
            Self::Other => "other",
        }
    }
}

/// Something the user can tick.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerList {
    pub id: String,
    /// "songs", "liked" or "playlist".
    pub kind: &'static str,
    pub name: String,
    pub count: usize,
    /// Entries whose file is not on this PC, or cannot be played elsewhere.
    pub missing: usize,
    #[serde(skip)]
    pub files: Vec<PathBuf>,
}

impl PlayerList {
    fn new(kind: &'static str, id: String, name: String, entries: Vec<Option<PathBuf>>) -> Self {
        let total = entries.len();
        let files: Vec<PathBuf> = entries.into_iter().flatten().filter(|f| f.is_file()).collect();
        Self { id, kind, name, count: files.len(), missing: total - files.len(), files }
    }
}

/// The library file iTunes keeps up to date, if sharing it is switched on.
pub fn itunes_library(music: &Path) -> Option<PathBuf> {
    ["iTunes/iTunes Music Library.xml", "iTunes/iTunes Library.xml", "Apple Music/Library.xml"]
        .iter()
        .map(|p| music.join(p))
        .find(|p| p.is_file())
}

/// Lists what a player has. `place` is what the user chose, if anything, and
/// `own` is Audify's own folder, which holds nothing new.
pub fn scan(player: Player, place: Option<&Path>, music: Option<&Path>, own: &Path) -> Result<Vec<PlayerList>> {
    let nowhere = || Error::msg("Your Music folder could not be found. Please choose a folder.");
    let place = match (player, place) {
        (_, Some(place)) => place.to_path_buf(),
        (Player::Itunes, None) => music.and_then(itunes_library).ok_or_else(|| {
            Error::msg("The iTunes library file was not found. Please choose it yourself.")
        })?,
        (_, None) => music.map(Path::to_path_buf).ok_or_else(nowhere)?,
    };
    if places::is_private(&place) {
        return Err(Error::msg("This folder holds private data of other programs and is not searched"));
    }
    read(player, &place, own)
}

fn read(player: Player, place: &Path, own: &Path) -> Result<Vec<PlayerList>> {
    if player == Player::Itunes || has_extension(place, &["xml"]) {
        return itunes(place);
    }
    if place.is_file() {
        return Ok(vec![playlist(place)?]);
    }
    let own = display_path(own).to_lowercase();
    let mut songs = Vec::new();
    let mut lists = Vec::new();
    let entries = WalkDir::new(place).sort_by_file_name().into_iter().filter_entry(|e| {
        places::may_enter(e) && display_path(e.path()).to_lowercase() != own
    });
    for entry in entries.filter_map(std::result::Result::ok).filter(|e| e.file_type().is_file()) {
        if is_audio_file(entry.path()) {
            songs.push(Some(entry.into_path()));
        } else if has_extension(entry.path(), &PLAYLISTS) {
            match playlist(entry.path()) {
                Ok(list) => lists.push(list),
                Err(error) => log::warn!("{}: {error}", entry.path().display()),
            }
        }
    }
    if !songs.is_empty() {
        let name = if player == Player::Windows { "All songs".into() } else { file_name(place) };
        lists.insert(0, PlayerList::new("songs", "songs".into(), name, songs));
    }
    Ok(lists)
}

fn has_extension(path: &Path, wanted: &[&str]) -> bool {
    path.extension().is_some_and(|e| wanted.iter().any(|w| e.eq_ignore_ascii_case(w)))
}

// ---- Playlist files -------------------------------------------------------

fn playlist(path: &Path) -> Result<PlayerList> {
    if std::fs::metadata(path)?.len() > LARGEST_PLAYLIST {
        return Err(Error::msg("This playlist file is too large"));
    }
    let text = read_text(&std::fs::read(path)?);
    let folder = path.parent().unwrap_or(Path::new(""));
    let mut name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let places = if has_extension(path, &["m3u", "m3u8"]) {
        if let Some(title) = text.lines().find_map(|l| l.strip_prefix("#PLAYLIST:")) {
            name = title.trim().into();
        }
        text.lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(String::from)
            .collect()
    } else if has_extension(path, &["pls"]) {
        text.lines()
            .filter_map(|l| l.split_once('='))
            .filter(|(key, _)| {
                let key = key.trim().to_ascii_lowercase();
                key.strip_prefix("file").is_some_and(|n| n.parse::<u32>().is_ok())
            })
            .map(|(_, value)| value.trim().to_string())
            .collect()
    } else if has_extension(path, &PLAYLISTS) {
        let (title, places) = markup_playlist(&text);
        if let Some(title) = title {
            name = title;
        }
        places
    } else {
        return Err(Error::msg("This is not a playlist Audify can read"));
    };
    let entries = places.iter().map(|p| locate(p, folder)).collect();
    Ok(PlayerList::new("playlist", display_path(path), name, entries))
}

fn read_text(data: &[u8]) -> String {
    let wide = |unit: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = data[2..].as_chunks().0.iter().map(|&pair| unit(pair)).collect();
        String::from_utf16_lossy(&units)
    };
    match data {
        [0xff, 0xfe, ..] => wide(u16::from_le_bytes),
        [0xfe, 0xff, ..] => wide(u16::from_be_bytes),
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        // Old playlists use the Western letters of Windows, one byte each.
        _ => match std::str::from_utf8(data) {
            Ok(text) => text.into(),
            Err(_) => data.iter().map(|b| char::from(*b)).collect(),
        },
    }
}

/// WPL and ZPL (`<media src>`), ASX (`<ref href>`) and XSPF (`<location>`).
fn markup_playlist(text: &str) -> (Option<String>, Vec<String>) {
    let (mut title, mut places) = (None, Vec::new());
    let (mut inside, mut in_song) = ("", false);
    for piece in markup::pieces(text) {
        match piece {
            Piece::Open(name, attributes) => {
                inside = name;
                in_song |= ["track", "entry"].iter().any(|n| name.eq_ignore_ascii_case(n));
                let place = match name.to_ascii_lowercase().as_str() {
                    "media" => markup::attribute(attributes, "src"),
                    "ref" => markup::attribute(attributes, "href"),
                    _ => None,
                };
                places.extend(place);
            }
            Piece::Text(text) => {
                let text = markup::visible(text);
                if text.is_empty() {
                    continue;
                }
                if inside.eq_ignore_ascii_case("location") && in_song {
                    places.push(text);
                } else if inside.eq_ignore_ascii_case("title") && !in_song {
                    title.get_or_insert(text);
                }
            }
            Piece::Close(name) => {
                inside = "";
                in_song &= !["track", "entry"].iter().any(|n| name.eq_ignore_ascii_case(n));
            }
        }
    }
    (title, places)
}

/// The file an entry stands for. Web addresses are not files.
fn locate(place: &str, folder: &Path) -> Option<PathBuf> {
    if place.starts_with("file:") {
        return Url::parse(place).ok()?.to_file_path().ok();
    }
    if place.contains("://") {
        return None;
    }
    let joined = folder.join(place);
    // XSPF writes places as addresses, with %20 for a space.
    let path = if joined.is_file() || !place.contains('%') {
        joined
    } else {
        folder.join(crate::online::download::decode(place))
    };
    // Resolve "..", so a song has the same path in every playlist.
    let mut plain = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                plain.pop();
            }
            Component::CurDir => {}
            other => plain.push(other),
        }
    }
    Some(plain)
}

// ---- iTunes ---------------------------------------------------------------

/// Reads the "iTunes Music Library.xml" that iTunes shares with other programs.
fn itunes(path: &Path) -> Result<Vec<PlayerList>> {
    let wrong = || Error::msg("This is not an iTunes library file");
    if !path.is_file() {
        return Err(Error::msg("The iTunes library file could not be found"));
    }
    let library = plist::Value::from_file(path).map_err(|_| wrong())?;
    let library = library.as_dictionary().ok_or_else(wrong)?;
    let tracks = library.get("Tracks").and_then(plist::Value::as_dictionary).ok_or_else(wrong)?;

    let flag = |d: &plist::Dictionary, key: &str| {
        d.get(key).and_then(plist::Value::as_boolean).unwrap_or(false)
    };
    // Protected songs only play in iTunes; films and podcasts are no songs.
    let mut files: HashMap<String, Option<PathBuf>> = HashMap::new();
    let (mut all, mut loved) = (Vec::new(), Vec::new());
    for (id, track) in tracks {
        let Some(track) = track.as_dictionary() else { continue };
        if flag(track, "Has Video") || flag(track, "Podcast") || flag(track, "Movie") {
            continue;
        }
        let file = track
            .get("Location")
            .and_then(plist::Value::as_string)
            .and_then(|l| locate(l, Path::new("")))
            .filter(|f| !flag(track, "Protected") && is_audio_file(f));
        all.push(file.clone());
        if flag(track, "Loved") || flag(track, "Favorited") {
            loved.push(file.clone());
        }
        files.insert(id.clone(), file);
    }

    let mut lists = vec![PlayerList::new("songs", "songs".into(), "All songs".into(), all)];
    if !loved.is_empty() {
        lists.push(PlayerList::new("liked", "liked".into(), "Loved songs".into(), loved));
    }
    let playlists = library.get("Playlists").and_then(plist::Value::as_array);
    let mut seen = HashSet::new();
    for playlist in playlists.into_iter().flatten().filter_map(plist::Value::as_dictionary) {
        // The library itself, its sections such as "Podcasts", and folders.
        let own = ["Master", "Folder", "Music", "Movies", "TV Shows", "Podcasts", "Audiobooks"];
        if own.iter().any(|k| flag(playlist, k)) || playlist.contains_key("Distinguished Kind") {
            continue;
        }
        let Some(name) = playlist.get("Name").and_then(plist::Value::as_string) else { continue };
        let id = playlist
            .get("Playlist Persistent ID")
            .and_then(plist::Value::as_string)
            .unwrap_or(name)
            .to_string();
        let songs: Vec<_> = playlist
            .get("Playlist Items")
            .and_then(plist::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|i| i.as_dictionary()?.get("Track ID")?.as_unsigned_integer())
            .filter_map(|id| files.get(&id.to_string()).cloned())
            .collect();
        if !songs.is_empty() && seen.insert(id.clone()) {
            lists.push(PlayerList::new("playlist", id, name.into(), songs));
        }
    }
    Ok(lists)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &PlayerList) -> Vec<String> {
        list.files.iter().map(|f| file_name(f)).collect()
    }

    #[test]
    fn a_music_folder_with_playlists_is_read() {
        let folder = tempfile::tempdir().unwrap();
        let music = folder.path();
        for path in ["A/one.mp3", "A/two & three.mp3", "Audify/copy.mp3", "Playlists/x.txt"] {
            std::fs::create_dir_all(music.join(path).parent().unwrap()).unwrap();
            std::fs::write(music.join(path), "").unwrap();
        }
        let lists = music.join("Playlists");
        std::fs::write(
            lists.join("a.wpl"),
            r#"<?wpl version="1.0"?><smil><head><meta name="Generator" content="x"/><title>Road &amp; Sea</title></head>
               <body><seq><media src="..\A\two &amp; three.mp3"/><media src="..\A\gone.mp3"/><media src="..\A\one.mp3" cid="{1}"/></seq></body></smil>"#,
        )
        .unwrap();
        let wide: Vec<u8> = [0xff, 0xfe].into_iter()
            .chain("#EXTM3U\r\n#EXTINF:1,x\r\n..\\A\\one.mp3\r\nhttp://radio.example/live\r\n".encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        std::fs::write(lists.join("b.m3u8"), wide).unwrap();
        std::fs::write(lists.join("c.pls"), "[playlist]\nFile1=..\\A\\one.mp3\nTitle1=One\nNumberOfEntries=1").unwrap();
        std::fs::write(
            lists.join("d.xspf"),
            "<playlist><title>Mix</title><trackList><track><location>../A/two%20&amp;%20three.mp3</location><title>T</title></track></trackList></playlist>",
        )
        .unwrap();

        let found = read(Player::Windows, music, &music.join("Audify")).unwrap();
        assert_eq!(found[0].kind, "songs");
        assert_eq!(names(&found[0]), ["one.mp3", "two & three.mp3"]);
        assert_eq!(found[1].name, "Road & Sea");
        assert_eq!(names(&found[1]), ["two & three.mp3", "one.mp3"]);
        assert_eq!((found[1].count, found[1].missing), (2, 1));
        assert_eq!((names(&found[2]), found[2].missing), (vec!["one.mp3".into()], 1));
        assert_eq!(names(&found[3]), ["one.mp3"]);
        assert_eq!((found[4].name.as_str(), names(&found[4])), ("Mix", vec!["two & three.mp3".into()]));
        assert_eq!(found[1].files[1], found[3].files[0]);

        let one = read(Player::Other, &lists.join("c.pls"), music).unwrap();
        assert_eq!(one.len(), 1);
        assert!(read(Player::Other, &lists.join("x.txt"), music).is_err());
        assert!(scan(Player::Other, Some(Path::new("C:\\Users\\x\\AppData\\Local")), None, music).is_err());
    }

    #[test]
    fn an_itunes_library_is_read() {
        let folder = tempfile::tempdir().unwrap();
        let song = folder.path().join("one song.mp3");
        std::fs::write(&song, "").unwrap();
        let place = Url::from_file_path(&song).unwrap().to_string().replace("file:///", "file://localhost/");
        let track = |id: u32, rest: &str| {
            format!("<key>{id}</key><dict><key>Track ID</key><integer>{id}</integer><key>Location</key><string>{place}</string>{rest}</dict>")
        };
        let xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict><key>Tracks</key><dict>{}{}{}</dict>
               <key>Playlists</key><array>
               <dict><key>Name</key><string>Library</string><key>Master</key><true/></dict>
               <dict><key>Name</key><string>Mix</string><key>Playlist Persistent ID</key><string>AB</string>
               <key>Playlist Items</key><array><dict><key>Track ID</key><integer>2</integer></dict><dict><key>Track ID</key><integer>1</integer></dict></array></dict>
               </array></dict></plist>"#,
            track(1, "<key>Loved</key><true/>"),
            track(2, "<key>Protected</key><true/>"),
            track(3, "<key>Podcast</key><true/>"),
        );
        let file = folder.path().join("Library.xml");
        std::fs::write(&file, xml).unwrap();
        let found = read(Player::Itunes, &file, folder.path()).unwrap();
        let told: Vec<_> = found.iter().map(|l| (l.kind, l.name.as_str(), l.count, l.missing)).collect();
        assert_eq!(told, [("songs", "All songs", 1, 1), ("liked", "Loved songs", 1, 0), ("playlist", "Mix", 1, 1)]);
        std::fs::write(&file, "<html>").unwrap();
        assert!(read(Player::Itunes, &file, folder.path()).is_err());
        assert!(scan(Player::Itunes, None, Some(folder.path()), folder.path()).is_err());
    }
}
