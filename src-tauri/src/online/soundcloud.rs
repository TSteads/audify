//! The SoundCloud API. Its terms do not allow apps to save audio, not even of
//! tracks whose creators offer a download. For those, Audify opens the track's
//! page, where the creator's own download button is.

use serde_json::Value;
use url::Url;

use super::accounts::{Accounts, Profile};
use super::links::split_upload_title;
use super::spotify::text;
use super::{Remote, RemoteList, Service};
use crate::error::{Error, Result};

const API: &str = "https://api.soundcloud.com";

/// Newer answers identify things by `urn`, older ones by a numeric `id`.
fn identity(value: &Value) -> Option<String> {
    text(value, "/urn").or_else(|| value.get("id")?.as_i64().map(|id| id.to_string()))
}

pub fn profile(accounts: &Accounts) -> Result<Profile> {
    let me = accounts.get(Service::Soundcloud, &format!("{API}/me"), &|| false)?;
    Ok(Profile {
        name: text(&me, "/username").unwrap_or("SoundCloud".into()),
        url: text(&me, "/permalink_url"),
        image_url: text(&me, "/avatar_url"),
    })
}

fn each(
    accounts: &Accounts,
    first: String,
    stop: &dyn Fn() -> bool,
    handle: &mut dyn FnMut(&Value),
) -> Result<()> {
    let mut next = Some(first);
    while let Some(url) = next.take() {
        if stop() {
            return Ok(());
        }
        // The sign-in must never be sent anywhere else.
        if !url.starts_with(&format!("{API}/")) {
            return Err(Error::msg("SoundCloud sent an unexpected address"));
        }
        let page = accounts.get(Service::Soundcloud, &url, stop)?;
        let entries = page.get("collection").unwrap_or(&page).as_array();
        for entry in entries.into_iter().flatten() {
            handle(entry);
        }
        next = text(&page, "/next_href");
    }
    Ok(())
}

fn list(entry: &Value, kind: &str) -> Option<RemoteList> {
    // Liked playlists may be wrapped together with the time of the like.
    let entry = entry.get("playlist").filter(|p| p.is_object()).unwrap_or(entry);
    Some(RemoteList {
        kind: kind.into(),
        id: identity(entry)?,
        name: text(entry, "/title")?,
        owner: text(entry, "/user/username"),
        count: entry.get("track_count").and_then(Value::as_i64),
        url: text(entry, "/permalink_url"),
        artwork_url: text(entry, "/artwork_url"),
    })
}

pub fn lists(accounts: &Accounts) -> Result<Vec<RemoteList>> {
    let mut lists = vec![RemoteList {
        kind: "liked".into(),
        id: "liked".into(),
        name: "Liked tracks".into(),
        owner: None,
        count: None,
        url: Some("https://soundcloud.com/you/likes".into()),
        artwork_url: None,
    }];
    for (path, kind) in [("me/playlists", "playlist"), ("me/likes/playlists", "likedPlaylist")] {
        let url = format!("{API}/{path}?show_tracks=false&linked_partitioning=true&limit=200");
        each(accounts, url, &|| false, &mut |entry| lists.extend(list(entry, kind)))?;
    }
    Ok(lists)
}

fn track(entry: &Value) -> Option<Remote> {
    let entry = entry.get("track").filter(|t| t.is_object()).unwrap_or(entry);
    let offered = entry.get("downloadable").and_then(Value::as_bool).unwrap_or(false);
    let artist = text(entry, "/metadata_artist").or(text(entry, "/user/username"));
    let (title, artist) = split_upload_title(&text(entry, "/title")?, artist.as_deref());
    Some(Remote {
        service: "soundcloud",
        id: identity(entry)?,
        title,
        artist,
        duration: entry.get("duration").and_then(Value::as_f64).map(|ms| ms / 1000.0),
        url: text(entry, "/permalink_url").unwrap_or_default(),
        artwork_url: text(entry, "/artwork_url").or(text(entry, "/user/avatar_url")),
        offered,
        ..Default::default()
    })
}

pub fn read(
    accounts: &Accounts,
    kind: &str,
    id: &str,
    stop: &dyn Fn() -> bool,
    found: &mut dyn FnMut(Remote, usize),
) -> Result<()> {
    let path = match kind {
        "liked" => "me/likes/tracks".to_string(),
        "playlist" | "likedPlaylist" => format!("playlists/{id}/tracks"),
        _ => return Err(Error::msg("Audify cannot import this kind of SoundCloud link")),
    };
    let url = format!("{API}/{path}?linked_partitioning=true&limit=200");
    each(accounts, url, stop, &mut |entry| {
        if let Some(song) = track(entry) {
            found(song, 0);
        }
    })
}

pub enum Resolved {
    Track(Box<Remote>),
    List(RemoteList),
}

/// Finds out what a soundcloud.com link leads to.
pub fn resolve(accounts: &Accounts, link: &str) -> Result<Resolved> {
    let mut url = Url::parse(&format!("{API}/resolve")).expect("a valid address");
    url.query_pairs_mut().append_pair("url", link);
    let answer = accounts.get(Service::Soundcloud, url.as_str(), &|| false)?;
    match answer.get("kind").and_then(Value::as_str) {
        Some("playlist") => list(&answer, "playlist").map(Resolved::List),
        _ if answer.get("track_count").is_some() && answer.get("duration").is_none() => {
            list(&answer, "playlist").map(Resolved::List)
        }
        _ => track(&answer).map(|t| Resolved::Track(Box::new(t))),
    }
    .ok_or_else(|| Error::msg("Please use the link of a SoundCloud track or playlist"))
}
