//! Playlists and likes that reach Audify without an account: a page the user
//! copied in the browser, links copied in an app, or the copy of their data
//! that Spotify gives its users.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use url::Url;
use walkdir::WalkDir;

use super::markup::{self, Piece};
use crate::error::{Error, Result};
use crate::online::links::{self, split_video_title, Link};
use crate::online::spotify::text;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Song {
    pub url: String,
    /// Missing when only a link was copied. It is looked up while importing.
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub duration: Option<f64>,
    pub artwork_url: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SongList {
    pub service: String,
    /// "playlist" or "liked".
    pub kind: String,
    /// Recognises the same list next time. Empty if it cannot be known.
    pub id: String,
    pub name: String,
    pub url: Option<String>,
    pub songs: Vec<Song>,
}

/// The service and id behind a song's link, and the link without extras.
pub fn song_identity(link: &str) -> Option<(&'static str, String, String)> {
    Some(match links::identify(link).ok()? {
        Link::YouTube(id) => {
            let url = format!("https://www.youtube.com/watch?v={id}");
            ("youtube", id, url)
        }
        Link::Spotify(kind, id) if kind == "track" => {
            let url = format!("https://open.spotify.com/track/{id}");
            ("spotify", id, url)
        }
        Link::Soundcloud(url) => {
            let url = url.split(['?', '#']).next()?.trim_end_matches('/').to_string();
            ("soundcloud", url.clone(), url)
        }
        _ => return None,
    })
}

// ---- Copied pages ---------------------------------------------------------

struct Anchor {
    url: Url,
    text: String,
}

/// The links and the first heading of a page.
fn outline(html: &str, base: &Url) -> (Vec<Anchor>, Option<String>) {
    let (mut anchors, mut heading) = (Vec::new(), None);
    let mut link: Option<(Url, String)> = None;
    let mut title: Option<String> = None;
    let mut hidden = false;
    for piece in markup::pieces(html) {
        match piece {
            Piece::Open(name, attributes) => {
                if name.eq_ignore_ascii_case("a") {
                    link = markup::attribute(attributes, "href")
                        .and_then(|href| base.join(&href).ok())
                        .map(|url| (url, String::new()));
                } else if name.eq_ignore_ascii_case("h1") {
                    title = Some(String::new());
                }
                hidden = ["script", "style"].iter().any(|n| name.eq_ignore_ascii_case(n));
            }
            Piece::Text(text) if !hidden => {
                for target in [link.as_mut().map(|(_, t)| t), title.as_mut()].into_iter().flatten() {
                    target.push_str(text);
                    target.push(' ');
                }
            }
            Piece::Text(_) => {}
            Piece::Close(name) => {
                hidden = false;
                if name.eq_ignore_ascii_case("a") {
                    if let Some((url, text)) = link.take() {
                        anchors.push(Anchor { url, text: markup::visible(&text) });
                    }
                } else if name.eq_ignore_ascii_case("h1") {
                    let text = title.take().map(|t| markup::visible(&t));
                    heading = heading.or(text.filter(|t| !t.is_empty()));
                }
            }
        }
    }
    (anchors, heading)
}

/// Reads a playlist or likes page that was copied as a whole. Returns nothing
/// for any other page.
pub fn from_page(html: &str, source: &str) -> Option<SongList> {
    let page = Url::parse(source).ok()?;
    match page.host_str()?.trim_start_matches("www.") {
        "soundcloud.com" => soundcloud_page(html, &page),
        "youtube.com" | "music.youtube.com" => youtube_page(html, &page),
        _ => None,
    }
}

fn segments(url: &Url) -> Vec<&str> {
    url.path_segments().into_iter().flatten().filter(|p| !p.is_empty()).collect()
}

fn soundcloud_page(html: &str, page: &Url) -> Option<SongList> {
    let path = segments(page);
    let set = match path.as_slice() {
        [_, "likes"] => None,
        [user, "sets", set, ..] => Some(format!("{user}/sets/{set}")),
        _ => return None,
    };
    let (anchors, heading) = outline(html, page);
    // Pages of the site itself, which look like people or tracks otherwise.
    const PAGES: [&str; 14] = [
        "you", "discover", "stream", "feed", "upload", "search", "pages", "charts", "settings",
        "messages", "notifications", "people", "tags", "terms-of-use",
    ];
    const TABS: [&str; 12] = [
        "likes", "sets", "tracks", "albums", "reposts", "popular-tracks", "comments", "followers",
        "following", "spotlight", "recommended", "toptracks",
    ];
    let mut songs: Vec<Song> = Vec::new();
    let mut artist: Option<(String, String)> = None;
    for anchor in &anchors {
        if anchor.url.host_str().map(|h| h.trim_start_matches("www.")) != Some("soundcloud.com") {
            continue;
        }
        match segments(&anchor.url).as_slice() {
            [user] if !PAGES.contains(user) && !anchor.text.is_empty() => {
                artist = Some((user.to_string(), anchor.text.clone()));
            }
            [user, track] if !PAGES.contains(user) && !TABS.contains(track) => {
                let part_of = anchor.url.query_pairs().find(|(k, _)| k == "in").map(|(_, v)| v);
                // Songs of a playlist name it; songs of other lists on the page do too.
                if part_of.as_deref() != set.as_deref() || anchor.text.is_empty() {
                    continue;
                }
                let url = format!("https://soundcloud.com/{user}/{track}");
                if songs.iter().any(|s| s.url == url) {
                    continue;
                }
                let name = artist.as_ref().filter(|(u, _)| u == user).map(|(_, name)| name.clone());
                songs.push(Song {
                    url,
                    title: Some(anchor.text.clone()),
                    artist: Some(name.unwrap_or_else(|| user.replace(['-', '_'], " "))),
                    ..Default::default()
                });
            }
            _ => {}
        }
    }
    let url = format!("https://soundcloud.com/{}", path.join("/"));
    Some(match set {
        Some(set) => SongList {
            service: "soundcloud".into(),
            kind: "playlist".into(),
            name: heading.unwrap_or_else(|| path[2].replace('-', " ")),
            id: set,
            url: Some(url),
            songs,
        },
        None => SongList {
            service: "soundcloud".into(),
            kind: "liked".into(),
            id: "liked".into(),
            name: "Liked tracks".into(),
            url: Some(url),
            songs,
        },
    })
}

fn youtube_page(html: &str, page: &Url) -> Option<SongList> {
    if segments(page) != ["playlist"] {
        return None;
    }
    let query = |url: &Url, key: &str| {
        url.query_pairs().find(|(k, _)| k == key).map(|(_, v)| v.into_owned())
    };
    let id = query(page, "list")?;
    let liked = matches!(id.as_str(), "LL" | "LM");
    let (anchors, heading) = outline(html, page);
    // Pictures, buttons and the heading lead to videos too; the title is the
    // one with a place in the list, or else the last text that is a name.
    struct Video {
        id: String,
        title: String,
        sure: bool,
        channel: Option<String>,
    }
    let mut videos: Vec<Video> = Vec::new();
    for anchor in &anchors {
        let text = anchor.text.as_str();
        if text.is_empty() {
            continue;
        }
        let path = segments(&anchor.url);
        if path == ["watch"] {
            let Some(video) = query(&anchor.url, "v") else { continue };
            // Suggestions below the list do not belong to it.
            if query(&anchor.url, "list").is_some_and(|l| l != id) {
                continue;
            }
            let duration = text.chars().all(|c| c.is_ascii_digit() || c == ':');
            if duration || Some(text) == heading.as_deref() {
                continue;
            }
            let sure = query(&anchor.url, "index").is_some();
            match videos.iter_mut().find(|v| v.id == video) {
                Some(known) if known.sure && !sure => {}
                Some(known) => (known.title, known.sure) = (text.into(), sure),
                None => videos.push(Video { id: video, title: text.into(), sure, channel: None }),
            }
        } else if path.first().is_some_and(|p| *p == "channel" || p.starts_with('@')) {
            if let Some(last) = videos.last_mut() {
                last.channel.get_or_insert_with(|| text.into());
            }
        }
    }
    // With places known, everything without one is a button.
    if videos.iter().any(|v| v.sure) {
        videos.retain(|v| v.sure);
    }
    let songs = videos
        .into_iter()
        .map(|video| {
            let (title, artist) = split_video_title(&video.title, video.channel.as_deref().unwrap_or(""));
            Song {
                url: format!("https://www.youtube.com/watch?v={}", video.id),
                title: Some(title),
                artist,
                artwork_url: Some(format!("https://i.ytimg.com/vi/{}/mqdefault.jpg", video.id)),
                ..Default::default()
            }
        })
        .collect();
    Some(SongList {
        service: "youtube".into(),
        kind: if liked { "liked" } else { "playlist" }.into(),
        name: if liked { "Liked music".into() } else { heading.unwrap_or("YouTube playlist".into()) },
        url: Some(format!("https://www.youtube.com/playlist?list={id}")),
        id,
        songs,
    })
}

/// A list made of nothing but links, such as songs copied in the Spotify app.
pub fn from_links(service: &str, copied: &[String]) -> Option<SongList> {
    let mut songs: Vec<Song> = Vec::new();
    for link in copied {
        if let Some((from, _, url)) = song_identity(link) {
            if from == service && !songs.iter().any(|s| s.url == url) {
                songs.push(Song { url, ..Default::default() });
            }
        }
    }
    (!songs.is_empty()).then(|| SongList {
        service: service.into(),
        kind: "playlist".into(),
        songs,
        ..Default::default()
    })
}

// ---- Spotify's copy of the user's data ------------------------------------

/// Reads `Playlist1.json` and `YourLibrary.json` from the files or folders the
/// user picked. Everything else in there stays unread.
pub fn from_spotify_export(chosen: &[PathBuf]) -> Result<Vec<SongList>> {
    let mut lists: Vec<SongList> = Vec::new();
    for path in chosen {
        let files = WalkDir::new(path).max_depth(4).sort_by_file_name();
        for file in files.into_iter().filter_map(std::result::Result::ok) {
            let name = file.file_name().to_string_lossy().to_lowercase();
            let wanted = name.starts_with("playlist") || name.starts_with("yourlibrary");
            if file.file_type().is_file() && wanted && name.ends_with(".json") {
                lists.extend(spotify_file(&read_json(file.path())?));
            }
        }
    }
    // Playlists may share a name, but each stays a playlist of its own.
    let mut names = HashMap::new();
    for list in lists.iter_mut().filter(|l| l.kind == "playlist") {
        let times = names.entry(list.id.clone()).or_insert(0);
        *times += 1;
        if *times > 1 {
            list.id = format!("{}#{times}", list.id);
        }
    }
    if lists.is_empty() {
        return Err(Error::msg(
            "No playlists or liked songs were found there. Unpack the ZIP file from Spotify first, \
             then choose the folder it contains.",
        ));
    }
    Ok(lists)
}

fn read_json(path: &Path) -> Result<Value> {
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    if std::fs::metadata(path)?.len() > 200 * 1024 * 1024 {
        return Err(Error::msg(format!("{name} is too large")));
    }
    serde_json::from_slice(&std::fs::read(path)?)
        .map_err(|_| Error::msg(format!("{name} is damaged and cannot be read")))
}

fn spotify_file(data: &Value) -> Vec<SongList> {
    let array = |value: &Value, key: &str| {
        value.get(key).and_then(Value::as_array).cloned().unwrap_or_default()
    };
    let song = |value: &Value, title: &str, artist: &str, album: &str, uri: &str| {
        let (_, _, url) = song_identity(&text(value, uri)?)?;
        let title = Some(text(value, title)?);
        Some(Song {
            url,
            title,
            artist: text(value, artist),
            album: text(value, album),
            ..Default::default()
        })
    };
    let mut lists = Vec::new();
    let liked: Vec<Song> = array(data, "tracks")
        .iter()
        .filter_map(|t| song(t, "/track", "/artist", "/album", "/uri"))
        .collect();
    if !liked.is_empty() {
        lists.push(SongList {
            service: "spotify".into(),
            kind: "liked".into(),
            id: "liked".into(),
            name: "Liked Songs".into(),
            url: None,
            songs: liked,
        });
    }
    for playlist in array(data, "playlists") {
        let Some(name) = text(&playlist, "/name") else { continue };
        let songs = array(&playlist, "items")
            .iter()
            .filter_map(|item| item.get("track"))
            .filter_map(|t| song(t, "/trackName", "/artistName", "/albumName", "/trackUri"))
            .collect();
        lists.push(SongList {
            service: "spotify".into(),
            kind: "playlist".into(),
            id: format!("export:{name}"),
            name,
            url: None,
            songs,
        });
    }
    lists
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(list: &SongList) -> Vec<String> {
        list.songs
            .iter()
            .map(|s| format!("{} by {}", s.title.as_deref().unwrap(), s.artist.as_deref().unwrap_or("?")))
            .collect()
    }

    #[test]
    fn soundcloud_pages_are_read() {
        let likes = r#"<a href="/discover">Home</a><a href="/you/likes">Likes</a>
            <li><a href="https://soundcloud.com/mara-venn"><span>Mara &amp; Venn</span></a>
              <a href="https://soundcloud.com/mara-venn/harbour-lights"><span>Harbour Lights</span></a>
              <a href="https://soundcloud.com/mara-venn/harbour-lights/comments">4</a></li>
            <li><a href="/friend">Friend</a><a href="/friend/sets/mix">Mix</a>
              <a href="/dj/inside?in=friend/sets/mix">Inside</a></li>
            <li><a href="/neon_orchard/after-rain">After Rain</a></li>
            <a href="/tags/house">#house</a><a href="https://elsewhere.example/a/b">x</a>"#;
        let list = from_page(likes, "https://soundcloud.com/you/likes").unwrap();
        assert_eq!((list.kind.as_str(), list.id.as_str()), ("liked", "liked"));
        assert_eq!(told(&list), ["Harbour Lights by Mara & Venn", "After Rain by neon orchard"]);
        assert_eq!(list.songs[0].url, "https://soundcloud.com/mara-venn/harbour-lights");

        let set = r#"<h1><span> </span></h1><h1>Late&nbsp;Set</h1>
            <a href="/a/one?in=me/sets/late">One</a><a href="/a/one?in=me/sets/late">One</a>
            <a href="/b/two?in=other/sets/x">Two</a><a href="/c/three">Three</a>"#;
        let list = from_page(set, "https://soundcloud.com/me/sets/late?si=1").unwrap();
        assert_eq!((list.name.as_str(), list.id.as_str()), ("Late Set", "me/sets/late"));
        assert_eq!(told(&list), ["One by a"]);
        assert!(from_page(set, "https://soundcloud.com/discover").is_none());
        assert!(from_page(set, "https://bank.example/you/likes").is_none());
    }

    #[test]
    fn youtube_pages_are_read() {
        let page = r#"<h1></h1><h1>Road Trip</h1><a href="/channel/UC0">by Me</a>
            <a href="/watch?v=aaa&amp;list=PL1">Play all</a><a href="/watch?v=aaa&amp;list=PL1">Road Trip</a>
            <a href="/watch?v=aaa&amp;list=PL1&amp;index=1">2:58</a>
            <a href="/watch?v=aaa&amp;list=PL1&amp;index=1">Neon Orchard - Night Market (Official Video)</a>
            <a href="/@neon">Neon</a>
            <a href="/watch?v=bbb&amp;list=PL1&amp;index=2">Winter Coat</a><a href="/channel/UC1">Eilidh Marsh - Topic</a>
            <a href="/watch?v=zzz&amp;list=PL2&amp;index=1">Another list</a><a href="/watch?v=yyy">Suggestion</a>"#;
        let list = from_page(page, "https://www.youtube.com/playlist?list=PL1").unwrap();
        assert_eq!((list.name.as_str(), list.kind.as_str()), ("Road Trip", "playlist"));
        assert_eq!(told(&list), ["Night Market by Neon Orchard", "Winter Coat by Eilidh Marsh"]);

        // YouTube Music does not number its links.
        let music = r#"<a href="watch?v=ccc&amp;list=LM">After Rain</a><a href="channel/UC2">Neon Orchard</a>"#;
        let list = from_page(music, "https://music.youtube.com/playlist?list=LM").unwrap();
        assert_eq!((list.kind.as_str(), told(&list)), ("liked", vec!["After Rain by Neon Orchard".into()]));
        assert!(from_page(page, "https://www.youtube.com/watch?v=aaa").is_none());
    }

    #[test]
    fn copied_links_become_a_list() {
        let links = ["https://open.spotify.com/track/abc?si=1", "spotify:track:abc", "spotify:track:def"];
        let list = from_links("spotify", &links.map(String::from)).unwrap();
        assert_eq!(list.songs.len(), 2);
        assert_eq!(list.songs[1].url, "https://open.spotify.com/track/def");
        assert!(from_links("youtube", &links.map(String::from)).is_none());
    }

    #[test]
    fn the_spotify_export_is_read() {
        let folder = tempfile::tempdir().unwrap();
        let inner = folder.path().join("Spotify Account Data");
        std::fs::create_dir(&inner).unwrap();
        std::fs::write(
            inner.join("Playlist1.json"),
            r#"{"playlists":[{"name":"Road","items":[
                {"track":{"trackName":"One","artistName":"A","albumName":"B","trackUri":"spotify:track:x1"},"episode":null},
                {"track":null,"episode":{}}]},{"name":"Empty","items":[]}]}"#,
        )
        .unwrap();
        std::fs::write(
            inner.join("YourLibrary.json"),
            r#"{"tracks":[{"artist":"A","album":"B","track":"Two","uri":"spotify:track:x2"}],"albums":[]}"#,
        )
        .unwrap();
        std::fs::write(inner.join("Payments.json"), "private, and not even JSON").unwrap();
        let lists = from_spotify_export(&[folder.path().into()]).unwrap();
        assert_eq!(lists.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["Road", "Empty", "Liked Songs"]);
        assert_eq!(told(&lists[0]), ["One by A"]);
        assert_eq!(told(&lists[2]), ["Two by A"]);
        std::fs::write(inner.join("Playlist1.json"), "{").unwrap();
        assert!(from_spotify_export(&[folder.path().into()]).is_err());
        assert!(from_spotify_export(&[folder.path().join("nothing")]).is_err());
    }
}
