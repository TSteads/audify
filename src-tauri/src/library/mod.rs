//! The music library: what is in it, how it is browsed and how it changes.

pub mod artwork;
pub mod credits;
pub mod edit;
pub mod import;
pub mod metadata;
pub mod queries;
pub mod recap;
pub mod store;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

pub const UNKNOWN_ARTIST: &str = "Unknown artist";

/// File extensions the player can decode.
pub const AUDIO_EXTENSIONS: &[&str] = &[
    "mp3", "flac", "wav", "ogg", "oga", "m4a", "m4b", "aac", "alac", "aif", "aiff", "caf", "mp2",
];

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: i64,
    pub path: String,
    pub managed: bool,
    pub title: String,
    pub artist_id: i64,
    pub artist: String,
    /// The artists one by one, with the guests the title names.
    pub artists: Vec<Credit>,
    pub album_id: Option<i64>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub genre: Option<String>,
    pub year: Option<i64>,
    pub track_no: Option<i64>,
    pub disc_no: Option<i64>,
    pub duration: f64,
    pub format: String,
    pub bitrate: Option<i64>,
    pub sample_rate: Option<i64>,
    pub file_size: i64,
    pub artwork: Option<String>,
    pub color: Option<String>,
    pub added_at: i64,
    pub liked: bool,
    pub play_count: i64,
    pub last_played_at: Option<i64>,
    pub missing: bool,
    /// Set for songs that a service plays: which online song it is, and where,
    /// such as "youtube".
    pub online_id: Option<i64>,
    pub service: Option<String>,
    /// The song's page there.
    pub url: Option<String>,
}

/// One of the artists of a song or an album.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Credit {
    pub id: i64,
    pub name: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Album {
    pub id: i64,
    pub title: String,
    pub artist_id: i64,
    pub artist: String,
    /// Only filled in for a single album.
    pub artists: Vec<Credit>,
    pub year: Option<i64>,
    pub artwork: Option<String>,
    pub color: Option<String>,
    pub track_count: i64,
    pub duration: f64,
    pub added_at: i64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Artist {
    pub id: i64,
    pub name: String,
    pub track_count: i64,
    pub album_count: i64,
    /// How often the user played their songs, and for how many seconds.
    pub plays: i64,
    pub seconds: f64,
    /// The name could stand for several artists.
    pub divisible: bool,
    pub artwork: Option<String>,
    pub color: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Genre {
    pub name: String,
    pub track_count: i64,
    pub artwork: Option<String>,
    pub color: Option<String>,
}

/// Where a list of songs comes from.
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum TrackSource {
    All,
    Liked,
    RecentlyAdded,
    RecentlyPlayed,
    Missing,
    /// Music files on this PC, as opposed to songs a service plays.
    Installed,
    Genre { name: String },
    Artist { id: i64 },
    Album { id: i64 },
    Playlist { id: i64 },
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sort {
    pub key: SortKey,
    #[serde(default)]
    pub desc: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum SortKey {
    /// The natural order of the source: playlist order, album order, etc.
    Default,
    Title,
    Artist,
    Album,
    AddedAt,
    Duration,
    Year,
    PlayCount,
}

/// An ordered list of songs. Only ids travel to the interface; it asks for the
/// details of the rows it actually shows.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackIds {
    pub ids: Vec<i64>,
    /// How many there are from each music service, and from "files".
    pub services: BTreeMap<String, i64>,
    /// Playlist entry ids, parallel to `ids`. Only set for playlists, where the
    /// same song can appear more than once.
    pub entries: Option<Vec<i64>>,
    pub duration: f64,
}

/// Lower-cases and strips accents, so "Beyoncé" and "beyonce" compare equal.
pub fn fold(text: &str) -> String {
    text.nfkd()
        .filter(|c| !is_combining_mark(*c))
        .collect::<String>()
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn is_audio_file(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| AUDIO_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}
