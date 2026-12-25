//! Direct links to audio files: checking what they are, and fetching them.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use ureq::http::Response;
use ureq::Body;
use url::Url;

use super::{http, Access, Remote};
use crate::error::{Error, Result};
use crate::library::{import, metadata, AUDIO_EXTENSIONS};

const LARGEST: u64 = 2 * 1024 * 1024 * 1024;
/// Enough to hold the tags and cover of nearly every file.
const PREVIEW: u64 = 1024 * 1024;
const SILENCE: Duration = Duration::from_secs(30);

pub fn decode(text: &str) -> String {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((&byte, tail)) = rest.split_first() {
        rest = tail;
        let hex = tail.get(..2).and_then(|h| std::str::from_utf8(h).ok());
        match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
            Some(value) if byte == b'%' => {
                bytes.push(value);
                rest = &tail[2..];
            }
            _ => bytes.push(byte),
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn header<'a>(response: &'a Response<Body>, name: &str) -> Option<&'a str> {
    response.headers().get(name)?.to_str().ok()
}

fn extension_of(name: &str) -> Option<&'static str> {
    let extension = name.rsplit_once('.')?.1.to_lowercase();
    AUDIO_EXTENSIONS.iter().copied().find(|e| *e == extension)
}

fn extension_for(content_type: &str) -> Option<&'static str> {
    Some(match content_type {
        "audio/mpeg" | "audio/mp3" | "audio/mpeg3" | "audio/x-mpeg" | "audio/x-mp3" => "mp3",
        "audio/flac" | "audio/x-flac" => "flac",
        "audio/wav" | "audio/x-wav" | "audio/wave" | "audio/vnd.wave" => "wav",
        "audio/ogg" | "application/ogg" | "audio/vorbis" => "ogg",
        "audio/mp4" | "audio/x-m4a" | "audio/m4a" => "m4a",
        "audio/aac" | "audio/aacp" => "aac",
        "audio/aiff" | "audio/x-aiff" => "aiff",
        _ => return None,
    })
}

/// The name the server gives the file, or the last part of the address.
fn remote_name(response: &Response<Body>, url: &str) -> String {
    let given = header(response, "content-disposition").and_then(|value| {
        value.split(';').map(str::trim).find_map(|part| {
            if let Some(name) = part.strip_prefix("filename*=") {
                return name.split("''").nth(1).map(decode);
            }
            part.strip_prefix("filename=").map(|n| n.trim_matches('"').to_string())
        })
    });
    given
        .or_else(|| {
            let url = Url::parse(url).ok()?;
            let last = url.path_segments()?.next_back()?;
            (!last.is_empty()).then(|| decode(last))
        })
        .unwrap_or_else(|| "download".into())
}

/// Opens the link, makes sure it is a supported audio file, and names it.
fn open_audio(url: &str) -> Result<(Response<Body>, String)> {
    let response = http::open(url)?;
    match response.status().as_u16() {
        200 | 206 => {}
        401 | 403 => {
            return Err(Error::msg("The website does not allow this file to be downloaded"))
        }
        404 | 410 => return Err(Error::msg("There is no file at this link any more")),
        status => return Err(Error::msg(format!("The website answered with error {status}"))),
    }
    let content_type = header(&response, "content-type")
        .and_then(|t| t.split(';').next())
        .unwrap_or("")
        .trim()
        .to_lowercase();
    if content_type.starts_with("text/") || content_type.contains("html") {
        return Err(Error::msg(
            "This link opens a web page, not an audio file. Look for a link that ends in .mp3 or similar.",
        ));
    }
    if response.body().content_length().is_some_and(|size| size > LARGEST) {
        return Err(Error::msg("This file is larger than 2 GB"));
    }
    let name = remote_name(&response, url);
    let extension = extension_of(&name).or(extension_for(&content_type)).ok_or_else(|| {
        Error::msg("This link does not lead to an audio file that Audify can play")
    })?;
    let stem = match name.rsplit_once('.') {
        Some((stem, _)) if extension_of(&name).is_some() => stem,
        _ => &name,
    };
    Ok((response, format!("{}.{extension}", import::safe_name(stem, "download"))))
}

/// Looks at a direct link without downloading all of it.
pub fn probe(url: &str) -> Result<Remote> {
    let (response, name) = open_audio(url)?;
    let size = response.body().content_length();
    let mut start = Vec::new();
    let _ = response.into_body().into_reader().take(PREVIEW).read_to_end(&mut start);
    if start.is_empty() {
        return Err(Error::msg("The file at this link is empty"));
    }
    let whole = size.is_some_and(|size| size <= start.len() as u64);

    let dir = tempdir()?;
    let path = dir.0.join(&name);
    fs::write(&path, &start)?;
    let details = metadata::read(&path, true, false).ok();
    if whole && details.is_none() {
        return Err(Error::msg("The file at this link is damaged or not really audio"));
    }
    let stem = name.rsplit_once('.').map_or(name.as_str(), |(stem, _)| stem).to_string();
    let host = Url::parse(url).ok().and_then(|u| u.host_str().map(String::from));
    let mut item = Remote {
        service: "web",
        id: url.into(),
        title: stem,
        url: url.into(),
        access: Access::Download,
        note: host.map(|h| match size {
            Some(size) => format!("From {h}, {:.1} MB", size as f64 / 1_048_576.0),
            None => format!("From {h}"),
        }),
        ..Default::default()
    };
    if let Some(details) = details {
        item.title = details.meta.title;
        item.artist = details.meta.artist;
        item.album = details.meta.album;
        // The start of a file says nothing about how long all of it is.
        item.duration = whole.then_some(details.meta.duration);
        item.artwork = details.artwork;
    }
    Ok(item)
}

/// A folder that is deleted again when it is no longer needed.
pub struct TempDir(pub PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn tempdir() -> Result<TempDir> {
    let dir = std::env::temp_dir().join(format!("audify-{:016x}", rand::random::<u64>()));
    fs::create_dir(&dir)?;
    Ok(TempDir(dir))
}

/// Downloads into `dir` and returns the file. `progress` gets 0 to 1.
pub fn fetch(
    url: &str,
    dir: &Path,
    stop: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(f64),
) -> Result<PathBuf> {
    let (response, name) = open_audio(url)?;
    let size = response.body().content_length();
    let path = dir.join(name);
    let mut file = fs::File::create_new(&path)?;

    // Reading on its own thread means a stalled server cannot block cancelling.
    let (tx, rx) = mpsc::sync_channel::<std::io::Result<Vec<u8>>>(8);
    std::thread::spawn(move || {
        let mut reader = response.into_body().into_reader();
        loop {
            let mut chunk = vec![0; 64 * 1024];
            let message = reader.read(&mut chunk).map(|n| {
                chunk.truncate(n);
                chunk
            });
            let finished = message.as_ref().map_or(true, Vec::is_empty);
            if tx.send(message).is_err() || finished {
                return;
            }
        }
    });

    let (mut received, mut last) = (0u64, Instant::now());
    loop {
        if stop() {
            return Err(Error::msg("Cancelled"));
        }
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(Ok(chunk)) if chunk.is_empty() => break,
            Ok(Ok(chunk)) => {
                last = Instant::now();
                received += chunk.len() as u64;
                if received > LARGEST {
                    return Err(Error::msg("This file is larger than 2 GB"));
                }
                file.write_all(&chunk)?;
                if let Some(size) = size.filter(|s| *s > 0) {
                    progress((received as f64 / size as f64).min(1.0));
                }
            }
            Ok(Err(error)) => {
                log::warn!("download interrupted: {error}");
                return Err(Error::msg("The download was interrupted. Please try again."));
            }
            Err(RecvTimeoutError::Timeout) if last.elapsed() < SILENCE => {}
            Err(_) => return Err(Error::msg("The website stopped sending. Please try again.")),
        }
    }
    if size.is_some_and(|size| received < size) {
        return Err(Error::msg("The download was cut short. Please try again."));
    }
    file.flush()?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_types() {
        assert_eq!(decode("a%20b%C3%A9+c%2"), "a bé+c%2");
        assert_eq!(extension_of("Song.MP3"), Some("mp3"));
        assert_eq!(extension_of("page.html"), None);
        assert_eq!(extension_for("audio/mpeg"), Some("mp3"));
        assert_eq!(extension_for("application/octet-stream"), None);
    }
}
