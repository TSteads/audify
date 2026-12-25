//! The YouTube Data API. It provides details only, never audio, and YouTube's
//! terms do not allow downloads.

use serde_json::Value;

use super::accounts::{Accounts, Profile};
use super::links::split_video_title;
use super::spotify::text;
use super::{Remote, RemoteList, Service};
use crate::error::{Error, Result};

const API: &str = "https://www.googleapis.com/youtube/v3";
/// YouTube's own number for the category "Music".
const MUSIC: &str = "10";

/// Why YouTube refused something.
pub fn reason(body: &Value) -> Option<&str> {
    body.pointer("/error/errors/0/reason")?.as_str()
}

fn get(accounts: &Accounts, path: &str, stop: &dyn Fn() -> bool) -> Result<Value> {
    accounts.get(Service::Youtube, &format!("{API}/{path}"), stop)
}

fn picture(value: &Value) -> Option<String> {
    text(value, "/snippet/thumbnails/medium/url").or(text(value, "/snippet/thumbnails/default/url"))
}

fn my_channel(accounts: &Accounts) -> Result<Value> {
    let answer = get(accounts, "channels?part=snippet,contentDetails&mine=true", &|| false)?;
    // A Google account does not need to have a channel.
    Ok(answer.pointer("/items/0").cloned().unwrap_or(Value::Null))
}

pub fn profile(accounts: &Accounts) -> Result<Profile> {
    let channel = my_channel(accounts)?;
    Ok(Profile {
        name: text(&channel, "/snippet/title").unwrap_or("YouTube".into()),
        url: text(&channel, "/id").map(|id| format!("https://www.youtube.com/channel/{id}")),
        image_url: picture(&channel),
    })
}

/// Follows the pages of a list and hands over the entries of each.
fn pages(
    accounts: &Accounts,
    path: &str,
    stop: &dyn Fn() -> bool,
    handle: &mut dyn FnMut(&[Value], usize) -> Result<()>,
) -> Result<()> {
    let mut next = String::new();
    loop {
        if stop() {
            return Ok(());
        }
        let page = get(accounts, &format!("{path}&maxResults=50{next}"), stop)?;
        let total = page.pointer("/pageInfo/totalResults").and_then(Value::as_u64).unwrap_or(0);
        handle(page.get("items").and_then(Value::as_array).map_or(&[], Vec::as_slice), total as usize)?;
        let Some(token) = text(&page, "/nextPageToken") else { return Ok(()) };
        if !safe(&token) {
            return Err(Error::msg("YouTube sent an unexpected answer"));
        }
        next = format!("&pageToken={token}");
    }
}

/// Whether an id can be put into an address as it is.
fn safe(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || "-_=".contains(c))
}

fn list(entry: &Value) -> Option<RemoteList> {
    let id = text(entry, "/id")?;
    Some(RemoteList {
        kind: "playlist".into(),
        name: text(entry, "/snippet/title")?,
        owner: text(entry, "/snippet/channelTitle"),
        count: entry.pointer("/contentDetails/itemCount").and_then(Value::as_i64),
        url: Some(format!("https://www.youtube.com/playlist?list={id}")),
        artwork_url: picture(entry),
        id,
    })
}

pub fn lists(accounts: &Accounts) -> Result<Vec<RemoteList>> {
    let mut lists = Vec::new();
    if let Some(id) = text(&my_channel(accounts)?, "/contentDetails/relatedPlaylists/likes") {
        lists.push(RemoteList {
            kind: "liked".into(),
            id,
            name: "Liked music".into(),
            owner: Some("Music among your liked videos".into()),
            count: None,
            url: Some("https://www.youtube.com/playlist?list=LL".into()),
            artwork_url: None,
        });
    }
    let path = "playlists?part=snippet,contentDetails&mine=true";
    pages(accounts, path, &|| false, &mut |entries, _| {
        lists.extend(entries.iter().filter_map(list));
        Ok(())
    })?;
    Ok(lists)
}

/// A playlist's own details, for links pasted by the user.
pub fn describe(accounts: &Accounts, id: &str) -> Result<RemoteList> {
    if !safe(id) {
        return Err(Error::msg("That is not a valid YouTube link"));
    }
    let answer = get(accounts, &format!("playlists?part=snippet,contentDetails&id={id}"), &|| false)?;
    answer
        .pointer("/items/0")
        .and_then(list)
        .ok_or_else(|| Error::msg("This playlist is private, or it does not exist"))
}

/// "PT1H4M13S" in seconds. Live streams have no length.
fn seconds(text: &str) -> Option<f64> {
    let (mut sum, mut number) = (0.0, String::new());
    for c in text.strip_prefix('P')?.chars() {
        match c {
            '0'..='9' => number.push(c),
            'T' => {}
            unit => {
                let value: f64 = number.parse().ok()?;
                number.clear();
                sum += value
                    * match unit {
                        'D' => 86400.0,
                        'H' => 3600.0,
                        'M' => 60.0,
                        'S' => 1.0,
                        _ => return None,
                    };
            }
        }
    }
    (sum > 0.0).then_some(sum)
}

/// Reads the videos of a list, in order. Of the liked videos, only music counts.
pub fn read(
    accounts: &Accounts,
    kind: &str,
    id: &str,
    stop: &dyn Fn() -> bool,
    found: &mut dyn FnMut(Remote, usize),
) -> Result<()> {
    if !matches!(kind, "liked" | "playlist") || !safe(id) {
        return Err(Error::msg("Audify cannot import this kind of YouTube link"));
    }
    let path = format!("playlistItems?part=snippet,contentDetails&playlistId={id}");
    pages(accounts, &path, stop, &mut |entries, total| {
        let ids: Vec<String> = entries
            .iter()
            .filter_map(|e| text(e, "/contentDetails/videoId"))
            .filter(|id| safe(id))
            .collect();
        if ids.is_empty() {
            return Ok(());
        }
        let details =
            get(accounts, &format!("videos?part=snippet,contentDetails&id={}", ids.join(",")), stop)?;
        let details = details.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
        for id in ids {
            // Deleted and private videos have no details.
            let Some(video) = details.iter().find(|v| text(v, "/id").as_ref() == Some(&id)) else {
                continue;
            };
            let music = text(video, "/snippet/categoryId").as_deref() == Some(MUSIC);
            let Some(name) = text(video, "/snippet/title").filter(|_| music || kind != "liked") else {
                continue;
            };
            let channel = text(video, "/snippet/channelTitle").unwrap_or_default();
            let (title, artist) = split_video_title(&name, &channel);
            let length = text(video, "/contentDetails/duration").and_then(|d| seconds(&d));
            found(
                Remote {
                    service: "youtube",
                    url: format!("https://www.youtube.com/watch?v={id}"),
                    id,
                    title,
                    artist,
                    duration: length,
                    artwork_url: picture(video),
                    ..Default::default()
                },
                total,
            );
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_are_read() {
        assert_eq!(seconds("PT15M51S"), Some(951.0));
        assert_eq!(seconds("PT1H4M13S"), Some(3853.0));
        assert_eq!(seconds("P1DT1S"), Some(86401.0));
        assert_eq!(seconds("P0D"), None);
        assert_eq!(seconds("soon"), None);
        assert!(!safe("a&key=b") && !safe("") && safe("PL-x_1"));
    }
}
