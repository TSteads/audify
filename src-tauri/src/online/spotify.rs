//! The Spotify Web API. It provides details only, never audio.

use serde_json::Value;

use super::accounts::{Accounts, Profile};
use super::{Remote, RemoteList, Service};
use crate::error::{Error, Result};

const API: &str = "https://api.spotify.com/v1";

pub fn text(value: &Value, path: &str) -> Option<String> {
    value.pointer(path)?.as_str().map(str::trim).filter(|s| !s.is_empty()).map(String::from)
}

/// Pictures come in several sizes, largest first. The middle one is plenty.
fn picture(value: &Value) -> Option<String> {
    let images = value.get("images")?.as_array()?;
    text(images.get(1).or(images.first())?, "/url")
}

fn link(value: &Value) -> Option<String> {
    text(value, "/external_urls/spotify")
}

pub fn profile(accounts: &Accounts) -> Result<Profile> {
    let me = accounts.get(Service::Spotify, &format!("{API}/me"), &|| false)?;
    Ok(Profile {
        name: text(&me, "/display_name").or(text(&me, "/id")).unwrap_or("Spotify".into()),
        url: link(&me),
        image_url: picture(&me),
    })
}

/// Follows the pages of a list and hands over every entry with the total.
fn each(
    accounts: &Accounts,
    first: String,
    root: &str,
    stop: &dyn Fn() -> bool,
    handle: &mut dyn FnMut(&Value, usize),
) -> Result<()> {
    let mut next = Some(first);
    while let Some(url) = next.take() {
        if stop() {
            return Ok(());
        }
        if !url.starts_with(API) {
            return Err(Error::msg("Spotify sent an unexpected address"));
        }
        let page = accounts.get(Service::Spotify, &url, stop)?;
        let page = page.pointer(root).unwrap_or(&Value::Null);
        let total = page.get("total").and_then(Value::as_u64).unwrap_or(0) as usize;
        for entry in page.get("items").and_then(Value::as_array).into_iter().flatten() {
            handle(entry, total);
        }
        next = text(page, "/next");
    }
    Ok(())
}

pub fn lists(accounts: &Accounts) -> Result<Vec<RemoteList>> {
    // First, as it also shows whether the sign-in still works.
    let mut playlists = Vec::new();
    each(accounts, format!("{API}/me/playlists?limit=50"), "", &|| false, &mut |entry, _| {
        let (Some(id), Some(name)) = (text(entry, "/id"), text(entry, "/name")) else { return };
        // `tracks` is the older name of `items`.
        let count = entry.pointer("/items/total").or(entry.pointer("/tracks/total"));
        playlists.push(RemoteList {
            kind: "playlist".into(),
            id,
            name,
            owner: text(entry, "/owner/display_name"),
            count: count.and_then(Value::as_i64),
            url: link(entry),
            artwork_url: picture(entry),
        });
    })?;
    let count = |url: String, path: &str| -> Option<i64> {
        accounts.get(Service::Spotify, &url, &|| false).ok()?.pointer(path)?.as_i64()
    };
    let mut lists = vec![
        RemoteList {
            kind: "liked".into(),
            id: "liked".into(),
            name: "Liked Songs".into(),
            owner: None,
            count: count(format!("{API}/me/tracks?limit=1"), "/total"),
            url: Some("https://open.spotify.com/collection/tracks".into()),
            artwork_url: None,
        },
        RemoteList {
            kind: "artists".into(),
            id: "artists".into(),
            name: "Followed artists".into(),
            owner: None,
            count: count(format!("{API}/me/following?type=artist&limit=1"), "/artists/total"),
            url: None,
            artwork_url: None,
        },
    ];
    lists.append(&mut playlists);
    Ok(lists)
}

fn track(value: &Value, album: Option<&Value>) -> Option<Remote> {
    // Podcasts can be in playlists as well.
    if value.get("type").and_then(Value::as_str).is_some_and(|t| t != "track") {
        return None;
    }
    let artists: Vec<String> = value
        .get("artists")?
        .as_array()?
        .iter()
        .filter_map(|a| text(a, "/name"))
        .collect();
    let album = value.get("album").or(album);
    let title = text(value, "/name")?;
    let local = value.get("is_local").and_then(Value::as_bool).unwrap_or(false);
    Some(Remote {
        service: "spotify",
        id: text(value, "/id")
            .or(text(value, "/uri"))
            .unwrap_or_else(|| format!("{}|{title}", artists.join("|"))),
        title,
        artist: (!artists.is_empty()).then(|| artists.join(", ")),
        album: album.and_then(|a| text(a, "/name")),
        duration: value.get("duration_ms").and_then(Value::as_f64).map(|ms| ms / 1000.0),
        url: link(value).unwrap_or_default(),
        artwork_url: album.and_then(picture),
        note: local.then(|| "Added to Spotify from someone's own files".into()),
        ..Default::default()
    })
}

/// A list's own details, for links pasted by the user.
pub fn describe(accounts: &Accounts, kind: &str, id: &str) -> Result<RemoteList> {
    let info = accounts.get(Service::Spotify, &format!("{API}/{kind}s/{id}"), &|| false)?;
    Ok(RemoteList {
        kind: kind.into(),
        id: id.into(),
        name: text(&info, "/name").unwrap_or("Spotify".into()),
        owner: text(&info, "/owner/display_name").or(text(&info, "/artists/0/name")),
        count: None,
        url: link(&info),
        artwork_url: picture(&info),
    })
}

/// Reads the songs of a list, in order.
pub fn read(
    accounts: &Accounts,
    kind: &str,
    id: &str,
    stop: &dyn Fn() -> bool,
    found: &mut dyn FnMut(Remote, usize),
) -> Result<()> {
    match kind {
        "playlist" => each(
            accounts,
            format!("{API}/playlists/{id}/items?limit=100&additional_types=track"),
            "",
            stop,
            &mut |entry, total| {
                // `track` is the older name of `item`. Removed songs are null.
                let song = entry.get("item").filter(|v| v.is_object()).or(entry.get("track"));
                if let Some(song) = song.and_then(|s| track(s, None)) {
                    found(song, total);
                }
            },
        ),
        "liked" => {
            each(accounts, format!("{API}/me/tracks?limit=50"), "", stop, &mut |entry, total| {
                if let Some(song) = entry.get("track").and_then(|s| track(s, None)) {
                    found(song, total);
                }
            })
        }
        "artists" => each(
            accounts,
            format!("{API}/me/following?type=artist&limit=50"),
            "/artists",
            stop,
            &mut |entry, total| {
                let (Some(id), Some(name)) = (text(entry, "/id"), text(entry, "/name")) else {
                    return;
                };
                let artist = Remote {
                    service: "spotify",
                    id,
                    title: name,
                    url: link(entry).unwrap_or_default(),
                    artwork_url: picture(entry),
                    is_artist: true,
                    ..Default::default()
                };
                found(artist, total);
            },
        ),
        "album" => {
            // Songs of an album do not repeat its name and cover.
            let album = accounts.get(Service::Spotify, &format!("{API}/albums/{id}"), stop)?;
            let url = format!("{API}/albums/{id}/tracks?limit=50");
            each(accounts, url, "", stop, &mut |entry, total| {
                if let Some(song) = track(entry, Some(&album)) {
                    found(song, total);
                }
            })
        }
        "track" => {
            let song = accounts.get(Service::Spotify, &format!("{API}/tracks/{id}"), stop)?;
            if let Some(song) = track(&song, None) {
                found(song, 1);
            }
            Ok(())
        }
        _ => Err(Error::msg("Audify cannot import this kind of Spotify link")),
    }
}
