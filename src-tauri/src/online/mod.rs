//! Everything that talks to the internet: looking up links, permitted
//! downloads, and the Spotify, SoundCloud and
//! YouTube accounts.
//!
//! Only official interfaces are used. Audio is downloaded solely from direct
//! links and from archive.org, never from YouTube, Spotify or SoundCloud,
//! whose terms forbid it. See `DEVELOPMENT_NOTES.md`.

pub mod accounts;
pub mod download;
pub mod http;
pub mod links;
pub mod oauth;
pub mod player_page;
pub mod secrets;
pub mod soundcloud;
pub mod spotify;
pub mod youtube;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum Service {
    Spotify,
    Soundcloud,
    Youtube,
}

impl Service {
    pub const ALL: [Self; 3] = [Self::Spotify, Self::Soundcloud, Self::Youtube];

    pub fn key(self) -> &'static str {
        match self {
            Self::Spotify => "spotify",
            Self::Soundcloud => "soundcloud",
            Self::Youtube => "youtube",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Spotify => "Spotify",
            Self::Soundcloud => "SoundCloud",
            Self::Youtube => "YouTube",
        }
    }
    /// Whether signing in needs a client secret besides the client ID.
    pub fn needs_secret(self) -> bool {
        self != Self::Spotify
    }
}

/// How a found item can become part of the library.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Access {
    /// Only its details may be used; the audio has to come from the user.
    #[default]
    LinkOnly,
    /// The address leads straight to an audio file.
    Download,
}

/// A song, or an artist, found online.
#[derive(Clone, Debug, Default)]
pub struct Remote {
    /// "spotify", "soundcloud", "youtube", "archive" or "web".
    pub service: &'static str,
    /// Identifies it within the service.
    pub id: String,
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub duration: Option<f64>,
    /// The page people can visit, or the file itself for downloads.
    pub url: String,
    pub artwork_url: Option<String>,
    /// A picture found inside the file.
    pub artwork: Option<Vec<u8>>,
    pub access: Access,
    /// The creator offers a download on the page itself.
    pub offered: bool,
    pub note: Option<String>,
    pub is_artist: bool,
}

/// A playlist, album or other list on a service.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteList {
    /// "playlist", "likedPlaylist", "album", "liked", "artists" or "track".
    pub kind: String,
    pub id: String,
    pub name: String,
    pub owner: Option<String>,
    pub count: Option<i64>,
    pub url: Option<String>,
    pub artwork_url: Option<String>,
}
