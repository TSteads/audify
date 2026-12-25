//! Works out what a pasted link leads to, and what may be done with it.

use serde_json::Value;
use url::Url;

use super::accounts::Accounts;
use super::soundcloud::{self, Resolved};
use super::spotify::{self, text};
use super::{download, http, Access, Remote, RemoteList, Service};
use crate::error::{Error, Result};

#[derive(Debug, PartialEq)]
pub enum Link {
    /// A video or song on YouTube or YouTube Music, by id.
    YouTube(String),
    YouTubeList,
    /// Kind and id, such as "playlist" and "37i9…".
    Spotify(String, String),
    Soundcloud(String),
    /// An item on archive.org, and a single file in it if one was linked.
    Archive(String, Option<String>),
    /// Anything else. It works if it leads straight to an audio file.
    Direct(String),
}

pub fn identify(link: &str) -> Result<Link> {
    let link = link.trim();
    if let Some(rest) = link.strip_prefix("spotify:") {
        if let Some((kind, id)) = rest.split_once(':') {
            return Ok(Link::Spotify(kind.into(), id.into()));
        }
    }
    let with_scheme =
        if link.contains("://") { link.to_string() } else { format!("https://{link}") };
    let url = Url::parse(&with_scheme).map_err(|_| Error::msg("That is not a valid link"))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(Error::msg("Only web links (http and https) can be imported"));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(Error::msg("Links that contain a user name or password are not supported"));
    }
    let host = url.host_str().unwrap_or("").trim_start_matches("www.").to_lowercase();
    if !host.contains('.') && host != "localhost" && !host.starts_with('[') {
        return Err(Error::msg("That is not a valid link"));
    }
    let parts: Vec<&str> = url.path_segments().into_iter().flatten().filter(|p| !p.is_empty()).collect();
    let query = |key: &str| url.query_pairs().find(|(k, _)| k == key).map(|(_, v)| v.into_owned());

    Ok(match host.as_str() {
        "youtu.be" => match parts.first() {
            Some(id) => Link::YouTube(id.to_string()),
            None => return Err(Error::msg("Please use the link of a video")),
        },
        "youtube.com" | "m.youtube.com" | "music.youtube.com" | "youtube-nocookie.com" => {
            match (query("v"), parts.as_slice()) {
                (Some(id), _) => Link::YouTube(id),
                (_, ["shorts" | "live" | "embed" | "v", id, ..]) => Link::YouTube(id.to_string()),
                (_, ["playlist", ..]) => Link::YouTubeList,
                _ => return Err(Error::msg("Please use the link of a video or song")),
            }
        }
        "open.spotify.com" => {
            // Links can start with a language, as in /intl-de/track/….
            let parts: Vec<_> = parts.into_iter().filter(|p| !p.starts_with("intl-")).collect();
            match parts.as_slice() {
                [kind @ ("track" | "album" | "playlist"), id, ..] => {
                    Link::Spotify(kind.to_string(), id.to_string())
                }
                ["collection", ..] => Link::Spotify("liked".into(), "liked".into()),
                _ => return Err(Error::msg("Please use the link of a song, album or playlist")),
            }
        }
        "soundcloud.com" | "m.soundcloud.com" | "on.soundcloud.com" => {
            Link::Soundcloud(url.to_string())
        }
        "archive.org" => match parts.as_slice() {
            ["details" | "download", item] => Link::Archive(item.to_string(), None),
            ["details" | "download", item, file @ ..] => {
                Link::Archive(item.to_string(), Some(download::decode(&file.join("/"))))
            }
            _ => return Err(Error::msg("Please use the link of an archive.org item")),
        },
        _ => Link::Direct(url.to_string()),
    })
}

/// What was found, with a list to name a playlist after if there is one.
pub struct Found {
    pub items: Vec<Remote>,
    pub list: Option<RemoteList>,
}

impl Found {
    fn one(item: Remote) -> Self {
        Self { items: vec![item], list: None }
    }
}

pub fn look_up(accounts: &Accounts, link: &str, stop: &dyn Fn() -> bool) -> Result<Found> {
    match identify(link)? {
        Link::YouTube(id) => youtube(&id, stop).map(Found::one),
        Link::YouTubeList => Err(Error::msg(
            "YouTube playlists cannot be read this way. Paste the links of the songs instead, one per line.",
        )),
        Link::Spotify(kind, id) => {
            let safe = |c: char| c.is_ascii_alphanumeric();
            if !id.chars().all(safe) || !kind.chars().all(safe) {
                return Err(Error::msg("That is not a valid Spotify link"));
            }
            if !accounts.is_connected(Service::Spotify) {
                return spotify_preview(&kind, &id, stop).map(Found::one);
            }
            let mut items = Vec::new();
            spotify::read(accounts, &kind, &id, stop, &mut |item, _| items.push(item))?;
            let list = match kind.as_str() {
                "playlist" | "album" => Some(spotify::describe(accounts, &kind, &id)?),
                _ => None,
            };
            Ok(Found { items, list })
        }
        Link::Soundcloud(link) => {
            if !accounts.is_connected(Service::Soundcloud) {
                return soundcloud_preview(&link, stop).map(Found::one);
            }
            match soundcloud::resolve(accounts, &link)? {
                Resolved::Track(track) => Ok(Found::one(*track)),
                Resolved::List(list) => {
                    let mut items = Vec::new();
                    let id = list.id.clone();
                    soundcloud::read(accounts, &list.kind, &id, stop, &mut |i, _| items.push(i))?;
                    Ok(Found { items, list: Some(list) })
                }
            }
        }
        Link::Archive(item, file) => archive(&item, file.as_deref(), stop),
        Link::Direct(url) => download::probe(&url).map(Found::one),
    }
}

fn oembed(endpoint: &str, link: &str, what: &str, stop: &dyn Fn() -> bool) -> Result<Value> {
    let mut url = Url::parse(endpoint).expect("a valid address");
    url.query_pairs_mut().append_pair("format", "json").append_pair("url", link);
    let answer = http::get(url.as_str(), None, stop)?;
    match answer.status.as_u16() {
        200 => Ok(answer.body),
        401 | 403 => Err(Error::msg(format!("This {what} is private, or may not be shared"))),
        400 | 404 => Err(Error::msg(format!("This {what} does not exist or was removed"))),
        status => Err(Error::msg(format!("The website answered with error {status}"))),
    }
}

fn youtube(id: &str, stop: &dyn Fn() -> bool) -> Result<Remote> {
    if !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err(Error::msg("That is not a valid YouTube link"));
    }
    let page = format!("https://www.youtube.com/watch?v={id}");
    let info = oembed("https://www.youtube.com/oembed", &page, "video", stop)?;
    let (title, artist) = split_video_title(
        &text(&info, "/title").unwrap_or("Untitled".into()),
        &text(&info, "/author_name").unwrap_or_default(),
    );
    Ok(Remote {
        service: "youtube",
        id: id.into(),
        title,
        artist,
        url: page,
        artwork_url: text(&info, "/thumbnail_url"),
        ..Default::default()
    })
}

/// Videos are usually called "Artist - Title (Official Video)".
fn split_video_title(title: &str, channel: &str) -> (String, Option<String>) {
    let mut title = title.to_string();
    // Remove remarks about the video, but keep "(Live)" or "(Remix)".
    while let Some((start, end)) = find_remark(&title) {
        title.replace_range(start..end, " ");
    }
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let channel = channel.trim_end_matches(" - Topic").trim_end_matches("VEVO").trim();
    for dash in [" - ", " – ", " — "] {
        if let Some((artist, song)) = title.split_once(dash) {
            if !artist.trim().is_empty() && !song.trim().is_empty() {
                return (song.trim().into(), Some(artist.trim().into()));
            }
        }
    }
    (title, (!channel.is_empty()).then(|| channel.into()))
}

fn find_remark(title: &str) -> Option<(usize, usize)> {
    const REMARKS: [&str; 12] = [
        "official", "video", "audio", "lyric", "visuali", "remaster", " hd", " hq", "4k", "uhd",
        "1080p", "m/v",
    ];
    for (open, close) in [('(', ')'), ('[', ']')] {
        for (start, _) in title.match_indices(open) {
            let Some(length) = title[start..].find(close) else { continue };
            let inside = format!(" {}", title[start + 1..start + length].to_lowercase());
            if REMARKS.iter().any(|r| inside.contains(r)) {
                return Some((start, start + length + 1));
            }
        }
    }
    None
}

fn spotify_preview(kind: &str, id: &str, stop: &dyn Fn() -> bool) -> Result<Remote> {
    if kind != "track" {
        return Err(Error::msg(
            "Connect Spotify to import playlists and albums. Links to single songs work without it.",
        ));
    }
    let page = format!("https://open.spotify.com/track/{id}");
    let info = oembed("https://open.spotify.com/oembed", &page, "song", stop)?;
    Ok(Remote {
        service: "spotify",
        id: id.into(),
        title: text(&info, "/title").unwrap_or("Untitled".into()),
        artist: text(&info, "/author_name"),
        url: page,
        artwork_url: text(&info, "/thumbnail_url"),
        note: Some("Connect Spotify to see the artist and find matches more reliably".into()),
        ..Default::default()
    })
}

fn soundcloud_preview(link: &str, stop: &dyn Fn() -> bool) -> Result<Remote> {
    let info = oembed("https://soundcloud.com/oembed", link, "track", stop)?;
    let html = text(&info, "/html").unwrap_or_default();
    if !html.contains("%2Ftracks%2F") {
        return Err(Error::msg(
            "Connect SoundCloud to import playlists. Links to single tracks work without it.",
        ));
    }
    let id: String = html
        .split("%2Ftracks%2F")
        .nth(1)
        .unwrap_or("")
        .trim_start_matches("soundcloud%3Atracks%3A")
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    let artist = text(&info, "/author_name");
    let mut title = text(&info, "/title").unwrap_or("Untitled".into());
    if let Some(artist) = &artist {
        title = title.trim_end_matches(&format!(" by {artist}")).to_string();
    }
    Ok(Remote {
        service: "soundcloud",
        id: if id.is_empty() { link.into() } else { format!("soundcloud:tracks:{id}") },
        title,
        artist,
        url: link.split(['?', '#']).next().unwrap_or(link).into(),
        artwork_url: text(&info, "/thumbnail_url"),
        ..Default::default()
    })
}

/// Seconds, or minutes and seconds, as archive.org writes both.
fn parse_length(text: &str) -> Option<f64> {
    text.split(':').try_fold(0.0, |sum, part| Some(sum * 60.0 + part.trim().parse::<f64>().ok()?))
}

/// Items in the Internet Archive, which offers its public files for download.
fn archive(item: &str, only: Option<&str>, stop: &dyn Fn() -> bool) -> Result<Found> {
    if !item.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) {
        return Err(Error::msg("That is not a valid archive.org link"));
    }
    let info = http::get(&format!("https://archive.org/metadata/{item}"), None, stop)?.body;
    archive_items(item, only, &info)
}

fn archive_items(item: &str, only: Option<&str>, info: &Value) -> Result<Found> {
    let Some(files) = info.get("files").and_then(Value::as_array) else {
        return Err(Error::msg("This archive.org item does not exist or was removed"));
    };
    // Fields can hold one value or several.
    let first = |value: &Value, key: &str| {
        text(value, &format!("/{key}")).or_else(|| text(value, &format!("/{key}/0")))
    };
    let meta = info.get("metadata").unwrap_or(&Value::Null);
    let name = first(meta, "title").unwrap_or(item.into());
    let creator = first(meta, "creator");
    let holds = |key: &str, wanted: &str| match meta.get(key) {
        Some(Value::String(one)) => one == wanted,
        Some(Value::Array(many)) => many.iter().any(|v| v == wanted),
        _ => false,
    };
    let locked = holds("access-restricted-item", "true") || holds("collection", "stream_only");
    let page = format!("https://archive.org/details/{item}");

    // Every recording is there in several formats. Prefer MP3, then lossless.
    let rank = |file: &Value| {
        let name = text(file, "/name")?.to_lowercase();
        let place = ["mp3", "flac", "m4a", "ogg", "wav", "aiff", "aif"]
            .iter()
            .position(|e| name.ends_with(&format!(".{e}")))?;
        // Small copies made for streaming come last.
        let reduced = text(file, "/format").is_some_and(|f| f.starts_with("64Kbps"));
        Some(place + if reduced { 10 } else { 0 })
    };
    let mut recordings: Vec<(String, usize, &Value)> = Vec::new();
    for file in files {
        let (Some(rank), Some(name)) = (rank(file), text(file, "/name")) else { continue };
        if only.is_some_and(|only| only != name) {
            continue;
        }
        let key = text(file, "/original").unwrap_or(name);
        match recordings.iter_mut().find(|(k, _, _)| *k == key) {
            Some(known) if known.1 > rank => (known.1, known.2) = (rank, file),
            Some(_) => {}
            None => recordings.push((key, rank, file)),
        }
    }
    if recordings.is_empty() {
        return Err(Error::msg("There is no music in this archive.org item"));
    }

    let single = recordings.len() == 1;
    let items = recordings
        .into_iter()
        .map(|(key, _, file)| {
            let original = files.iter().find(|f| text(f, "/name").as_ref() == Some(&key));
            let field = |key: &str| {
                first(file, key).or_else(|| original.and_then(|o| first(o, key)))
            };
            let file_name = text(file, "/name").unwrap_or_default();
            let private = locked || field("private").as_deref() == Some("true");
            let mut url = Url::parse("https://archive.org/download/").expect("a valid address");
            if let Ok(mut path) = url.path_segments_mut() {
                path.pop_if_empty().push(item).extend(file_name.split('/'));
            }
            let stem = file_name.rsplit('/').next().unwrap_or("").rsplit_once('.');
            Remote {
                service: "archive",
                id: format!("{item}/{file_name}"),
                title: field("title")
                    .or(single.then(|| name.clone()))
                    .or(stem.map(|(s, _)| s.replace('_', " ")))
                    .unwrap_or("Untitled".into()),
                artist: field("artist").or(field("creator")).or(creator.clone()),
                album: field("album").or((!single).then(|| name.clone())),
                duration: field("length").and_then(|l| parse_length(&l)),
                url: if private { page.clone() } else { url.to_string() },
                artwork_url: Some(format!("https://archive.org/services/img/{item}")),
                access: if private { Access::LinkOnly } else { Access::Download },
                note: if private {
                    Some("archive.org only allows listening to this online".into())
                } else {
                    first(meta, "licenseurl").map(|l| format!("Licence: {l}"))
                },
                ..Default::default()
            }
        })
        .collect();
    let list = (!single).then(|| RemoteList {
        kind: "album".into(),
        id: item.into(),
        name,
        owner: creator,
        count: None,
        url: Some(page),
        artwork_url: Some(format!("https://archive.org/services/img/{item}")),
    });
    Ok(Found { items, list })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn links_are_recognised() {
        let yt = |id: &str| Link::YouTube(id.into());
        for (link, expected) in [
            ("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=3", yt("dQw4w9WgXcQ")),
            ("youtu.be/dQw4w9WgXcQ?si=x", yt("dQw4w9WgXcQ")),
            ("https://music.youtube.com/watch?v=abc&list=RD", yt("abc")),
            ("https://youtube.com/shorts/abc", yt("abc")),
            ("https://www.youtube.com/playlist?list=PL1", Link::YouTubeList),
            (
                "https://open.spotify.com/intl-de/track/4uLU?si=1",
                Link::Spotify("track".into(), "4uLU".into()),
            ),
            ("spotify:playlist:37i9", Link::Spotify("playlist".into(), "37i9".into())),
            (
                "https://archive.org/download/item/a%20b.mp3",
                Link::Archive("item".into(), Some("a b.mp3".into())),
            ),
            ("https://example.com/a.mp3", Link::Direct("https://example.com/a.mp3".into())),
        ] {
            assert_eq!(identify(link).unwrap(), expected, "{link}");
        }
        assert!(matches!(identify("soundcloud.com/a/b").unwrap(), Link::Soundcloud(_)));
        for bad in ["", "hello", "ftp://a.com/x.mp3", "file:///C:/x.mp3", "https://u:p@a.com/x.mp3"] {
            assert!(identify(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn video_titles_are_split() {
        assert_eq!(
            split_video_title("Some Band - A Song (Official Video) [4K]", "SomeBandVEVO"),
            ("A Song".into(), Some("Some Band".into()))
        );
        assert_eq!(
            split_video_title("A Song (Live)", "Some Band - Topic"),
            ("A Song (Live)".into(), Some("Some Band".into()))
        );
    }

    #[test]
    fn archive_items_pick_one_file_per_recording() {
        let info = json!({
            "metadata": { "title": "Concert", "creator": ["The Band"], "licenseurl": "https://cc" },
            "files": [
                { "name": "one.flac", "source": "original", "title": "First", "length": "61.5" },
                { "name": "one.mp3", "source": "derivative", "original": "one.flac", "format": "VBR MP3" },
                { "name": "one_64kb.mp3", "source": "derivative", "original": "one.flac", "format": "64Kbps MP3" },
                { "name": "sub/two & more.mp3", "source": "original", "length": "02:05" },
                { "name": "cover.jpg", "source": "original" }
            ]
        });
        let found = archive_items("concert", None, &info).unwrap();
        assert_eq!(found.items.len(), 2);
        let one = &found.items[0];
        assert_eq!((one.title.as_str(), one.duration), ("First", Some(61.5)));
        assert_eq!(one.url, "https://archive.org/download/concert/one.mp3");
        assert_eq!(one.access, Access::Download);
        assert_eq!(found.items[1].url, "https://archive.org/download/concert/sub/two%20&%20more.mp3");
        assert_eq!(found.items[1].duration, Some(125.0));

        let mut locked = info.clone();
        locked["metadata"]["collection"] = json!(["etree", "stream_only"]);
        let found = archive_items("concert", Some("one.mp3"), &locked).unwrap();
        assert_eq!(found.items.len(), 1);
        assert_eq!(found.items[0].access, Access::LinkOnly);
        assert!(archive_items("x", None, &json!({})).is_err());
    }
}
