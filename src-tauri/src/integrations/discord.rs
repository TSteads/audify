//! Discord Rich Presence: "Listening to …" in the user's Discord profile.
//!
//! The Discord app on the same PC offers a named pipe for this. No sign-in is
//! needed, and nothing is sent anywhere else. Discord only wants to know which
//! application is speaking, by the ID of one from its developer portal.
//!
//! When someone does several things at once, Discord decides what comes first by
//! their kind: competing, streaming, playing, then all others, and the newest
//! among equals. Music is always below games that way, so to stay first a song
//! has to be shown as "Competing in Audify".

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::io::AsRawHandle;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Pipes::PeekNamedPipe;

use crate::db::now_ms;
use crate::library::UNKNOWN_ARTIST;
use crate::online::Service;
use crate::player::PlayerState;
use crate::settings::Settings;

/// Discord takes five updates in twenty seconds.
const PAUSE: Duration = Duration::from_secs(4);
/// How often to look for Discord while it is closed.
const RETRY: Duration = Duration::from_secs(15);
const TICK: Duration = Duration::from_millis(500);
/// How long Discord may take to answer the greeting.
const PATIENCE: Duration = Duration::from_secs(10);
/// A start time this close to the last one is the same.
const SAME: i64 = 2500;

const LISTENING: u8 = 2;
const COMPETING: u8 = 5;

const HELLO: u32 = 0;
const FRAME: u32 = 1;
const CLOSE: u32 = 2;
const PING: u32 = 3;
const PONG: u32 = 4;

/// The application that comes with this build, if any.
fn built_in() -> &'static str {
    option_env!("AUDIFY_DISCORD_APP_ID").unwrap_or_default().trim()
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum Status {
    Off,
    /// No application ID is known.
    NoApplication,
    /// Discord is not open.
    Waiting,
    Connected,
    Refused { reason: String },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    #[serde(flatten)]
    status: Status,
    /// This build brings its own application, so the user needs none.
    built_in: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct Song {
    title: String,
    artist: String,
    album: Option<String>,
    cover: Option<String>,
    /// The name of the service that plays it, and the page there.
    page: Option<(String, String)>,
    /// When it began and ends, in milliseconds since 1970.
    start: i64,
    end: Option<i64>,
}

enum Message {
    /// The ID of the application to use, or nothing while switched off.
    Use(Option<String>),
    /// Whether to stay above games.
    First(bool),
    Play(Option<Song>),
}

pub struct Discord {
    sender: Sender<Message>,
    status: Arc<Mutex<Status>>,
}

impl Discord {
    pub fn start(app: AppHandle, settings: &Settings) -> Self {
        let (sender, messages) = mpsc::channel();
        let status = Arc::new(Mutex::new(Status::Off));
        let shown = status.clone();
        let started = std::thread::Builder::new().name("discord".into()).spawn(move || {
            let report = move |status: Status| {
                let mut shown = shown.lock();
                if *shown != status {
                    log::info!("discord: {status:?}");
                    *shown = status;
                    let _ = app.emit("discord", ());
                }
            };
            run(&messages, &report);
        });
        if let Err(error) = started {
            log::error!("Discord cannot be used: {error}");
        }
        let discord = Self { sender, status };
        discord.apply(settings);
        discord
    }

    pub fn apply(&self, settings: &Settings) {
        let own = settings.discord_app.trim();
        let id = if own.is_empty() { built_in() } else { own };
        let _ = self.sender.send(Message::First(settings.discord_first));
        let _ = self.sender.send(Message::Use(settings.discord.then(|| id.to_string())));
    }

    pub fn update(&self, state: &PlayerState) {
        let song = state.track.as_ref().filter(|_| state.playing).map(|track| {
            let start = now_ms() - (state.position.max(0.0) * 1000.0) as i64;
            let duration = if state.duration > 0.0 { state.duration } else { track.duration };
            let is_web = |url: &&String| url.starts_with("https://");
            Song {
                title: track.title.clone(),
                artist: track.artist.clone(),
                album: track.album.clone(),
                cover: track.artwork.as_ref().filter(is_web).cloned(),
                page: track
                    .url
                    .as_ref()
                    .filter(is_web)
                    .zip(Service::ALL.iter().find(|s| track.service.as_deref() == Some(s.key())))
                    .map(|(url, service)| (service.name().to_string(), url.clone())),
                start,
                end: (duration > 0.0).then(|| start + (duration * 1000.0) as i64),
            }
        });
        let _ = self.sender.send(Message::Play(song));
    }

    pub fn view(&self) -> View {
        View { status: self.status.lock().clone(), built_in: !built_in().is_empty() }
    }
}

/// Discord only takes texts of 2 to 128 characters.
fn text(text: &str) -> Option<String> {
    let text = text.trim();
    let mut short: String = text.chars().take(128).collect();
    if text.chars().count() > 128 {
        short = text.chars().take(127).chain(['…']).collect();
    }
    match short.chars().count() {
        0 => None,
        1 => Some(format!("{short}\u{200b}")),
        _ => Some(short),
    }
}

/// What the profile shows. The title comes first, so the short line in lists of
/// friends reads "Listening to <title>".
fn activity(song: &Song, first: bool) -> Value {
    let mut activity = json!({
        "type": if first { COMPETING } else { LISTENING },
        "status_display_type": 2,
        "details": text(&song.title).unwrap_or_else(|| "A song".into()),
        "timestamps": { "start": song.start },
    });
    if let Some(end) = song.end {
        activity["timestamps"]["end"] = end.into();
    }
    if song.artist != UNKNOWN_ARTIST {
        if let Some(artist) = text(&song.artist) {
            activity["state"] = artist.into();
        }
    }
    // Without a picture, Discord shows the icon of the application.
    if let Some(cover) = song.cover.as_ref().filter(|url| url.len() <= 256) {
        activity["assets"] = json!({ "large_image": cover });
        if let Some(album) = song.album.as_deref().and_then(text) {
            activity["assets"]["large_text"] = album.into();
        }
    }
    if let Some((service, url)) = song.page.as_ref().filter(|(_, url)| url.len() <= 512) {
        activity["buttons"] = json!([{ "label": format!("Listen on {service}"), "url": url }]);
    }
    activity
}

/// Whether Discord shows this already.
fn is_same(a: &Option<Song>, b: &Option<Song>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            let place = |s: &Song| Song { start: 0, end: None, ..s.clone() };
            place(a) == place(b)
                && (a.start - b.start).abs() < SAME
                && a.end.is_some() == b.end.is_some()
                && (a.end.unwrap_or(0) - b.end.unwrap_or(0)).abs() < SAME
        }
        _ => false,
    }
}

fn run(messages: &mpsc::Receiver<Message>, report: &dyn Fn(Status)) {
    let mut id: Option<String> = None;
    let mut wanted: Option<Song> = None;
    let mut shown: Option<Song> = None;
    let mut link: Option<Link> = None;
    let mut sent_at: Option<Instant> = None;
    let mut tried_at: Option<Instant> = None;
    let mut refused = false;
    let mut first = false;
    loop {
        let message = if id.is_some() && !refused {
            messages.recv_timeout(TICK)
        } else {
            messages.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        // Only the latest song matters, e.g. while skipping.
        let mut next = match message {
            Ok(message) => Some(message),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        while let Some(message) = next {
            match message {
                Message::Use(new) if new != id => {
                    // Closing the pipe also clears the profile.
                    (link, shown, tried_at, sent_at, refused) = (None, None, None, None, false);
                    id = new;
                }
                Message::Use(_) => {}
                Message::First(new) => {
                    if new != first {
                        // Sends the song again.
                        (first, shown) = (new, None);
                    }
                }
                Message::Play(song) => {
                    // Discord may have been opened since.
                    if wanted.is_none() && song.is_some() {
                        tried_at = None;
                    }
                    wanted = song;
                }
            }
            next = messages.try_recv().ok();
        }

        let Some(application) = id.as_deref() else {
            report(Status::Off);
            continue;
        };
        if application.is_empty() || !application.bytes().all(|b| b.is_ascii_digit()) {
            refused = true;
            report(Status::NoApplication);
            continue;
        }
        if refused {
            continue;
        }
        if link.is_none() && tried_at.is_none_or(|at| at.elapsed() >= RETRY) {
            tried_at = Some(Instant::now());
            shown = None;
            link = Link::open(application).ok();
        }
        let Some(open) = &mut link else {
            report(Status::Waiting);
            continue;
        };
        let state = open.listen().and_then(|()| {
            let due = sent_at.is_none_or(|at| at.elapsed() >= PAUSE);
            if open.ready && due && !is_same(&shown, &wanted) {
                open.show(wanted.as_ref(), first)?;
                shown = wanted.clone();
                sent_at = Some(Instant::now());
            }
            Ok(open.ready)
        });
        match state {
            Ok(true) => report(Status::Connected),
            Ok(false) => {}
            Err(End::Refused(reason)) => {
                (link, refused) = (None, true);
                report(Status::Refused { reason });
            }
            Err(End::Lost(error)) => {
                log::info!("discord: the connection ended: {error}");
                link = None;
                report(Status::Waiting);
            }
        }
    }
}

enum End {
    /// Discord does not know the application.
    Refused(String),
    Lost(io::Error),
}

impl From<io::Error> for End {
    fn from(error: io::Error) -> Self {
        Self::Lost(error)
    }
}

struct Link {
    pipe: File,
    received: Vec<u8>,
    ready: bool,
    opened_at: Instant,
    /// Numbers the requests.
    nonce: u64,
}

impl Link {
    fn open(application: &str) -> io::Result<Self> {
        // Stands in for Discord in tests.
        let test = std::env::var("AUDIFY_DISCORD_PIPE").ok().filter(|_| cfg!(debug_assertions));
        let names = match test {
            Some(name) => vec![name],
            None => (0..10).map(|n| format!(r"\\?\pipe\discord-ipc-{n}")).collect(),
        };
        let pipe = names
            .iter()
            .find_map(|name| OpenOptions::new().read(true).write(true).open(name).ok())
            .ok_or(io::ErrorKind::NotFound)?;
        let mut link =
            Self { pipe, received: Vec::new(), ready: false, opened_at: Instant::now(), nonce: 0 };
        link.send(HELLO, &json!({ "v": 1, "client_id": application }))?;
        Ok(link)
    }

    fn send(&mut self, kind: u32, body: &Value) -> io::Result<()> {
        let body = body.to_string();
        let mut frame = Vec::with_capacity(8 + body.len());
        frame.extend(kind.to_le_bytes());
        frame.extend((body.len() as u32).to_le_bytes());
        frame.extend(body.as_bytes());
        self.pipe.write_all(&frame)
    }

    /// Shows a song in the profile, or nothing.
    fn show(&mut self, song: Option<&Song>, first: bool) -> io::Result<()> {
        self.nonce += 1;
        let mut args = json!({ "pid": std::process::id() });
        if let Some(song) = song {
            args["activity"] = activity(song, first);
        }
        let request =
            json!({ "cmd": "SET_ACTIVITY", "args": args, "nonce": self.nonce.to_string() });
        self.send(FRAME, &request)
    }

    /// Reads what has arrived, without waiting for more.
    fn listen(&mut self) -> Result<(), End> {
        let mut waiting = 0u32;
        // SAFETY: the handle is open as long as `self.pipe`.
        unsafe {
            PeekNamedPipe(HANDLE(self.pipe.as_raw_handle()), None, 0, None, Some(&mut waiting), None)
        }
        .map_err(io::Error::from)?;
        if waiting > 0 {
            let start = self.received.len();
            self.received.resize(start + waiting as usize, 0);
            let read = self.pipe.read(&mut self.received[start..])?;
            self.received.truncate(start + read);
        }
        while let Some((kind, body)) = take_frame(&mut self.received)? {
            match kind {
                PING => self.send(PONG, &body)?,
                CLOSE => {
                    let reason = body["message"].as_str().unwrap_or("Discord closed the connection");
                    // 4000: the ID is not one of an application.
                    return Err(match body["code"].as_i64() {
                        Some(4000) => End::Refused(reason.into()),
                        _ => End::Lost(io::Error::other(reason.to_string())),
                    });
                }
                FRAME if body["evt"] == "READY" => self.ready = true,
                FRAME if body["evt"] == "ERROR" => {
                    log::warn!("discord did not take the song: {}", body["data"]["message"]);
                }
                _ => {}
            }
        }
        if !self.ready && self.opened_at.elapsed() > PATIENCE {
            return Err(End::Lost(io::ErrorKind::TimedOut.into()));
        }
        Ok(())
    }
}

fn take_frame(received: &mut Vec<u8>) -> io::Result<Option<(u32, Value)>> {
    let number = |at: usize| -> Option<u32> {
        Some(u32::from_le_bytes(received.get(at..at + 4)?.try_into().ok()?))
    };
    let (Some(kind), Some(length)) = (number(0), number(4)) else { return Ok(None) };
    let end = 8 + length as usize;
    if length > 1 << 20 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    if received.len() < end {
        return Ok(None);
    }
    let body = serde_json::from_slice(&received[8..end]).unwrap_or(Value::Null);
    received.drain(..end);
    Ok(Some((kind, body)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song() -> Song {
        Song {
            title: "Be Gone".into(),
            artist: "Rival".into(),
            album: Some("Be Gone".into()),
            cover: Some("https://i.ytimg.com/a.jpg".into()),
            page: Some(("YouTube".into(), "https://youtu.be/a".into())),
            start: 10_000,
            end: Some(190_000),
        }
    }

    #[test]
    fn describes_the_song() {
        assert_eq!(
            activity(&song(), false),
            json!({
                "type": 2,
                "status_display_type": 2,
                "details": "Be Gone",
                "state": "Rival",
                "timestamps": { "start": 10_000, "end": 190_000 },
                "assets": { "large_image": "https://i.ytimg.com/a.jpg", "large_text": "Be Gone" },
                "buttons": [{ "label": "Listen on YouTube", "url": "https://youtu.be/a" }],
            })
        );
        assert_eq!(activity(&song(), true)["type"], 5);
        let plain = Song {
            title: "X".into(),
            artist: UNKNOWN_ARTIST.into(),
            album: None,
            cover: None,
            page: None,
            end: None,
            ..song()
        };
        assert_eq!(
            activity(&plain, false),
            json!({
                "type": 2,
                "status_display_type": 2,
                "details": "X\u{200b}",
                "timestamps": { "start": 10_000 },
            })
        );
        assert_eq!(text(&"é".repeat(200)).unwrap().chars().count(), 128);
    }

    #[test]
    fn only_news_count() {
        let shown = Some(song());
        let moved = |by: i64| Some(Song { start: 10_000 + by, end: Some(190_000 + by), ..song() });
        assert!(is_same(&shown, &moved(400)));
        assert!(!is_same(&shown, &moved(9000)));
        assert!(!is_same(&shown, &None));
        assert!(!is_same(&shown, &Some(Song { title: "Other".into(), ..song() })));
    }

    #[test]
    fn puts_frames_together() {
        let mut bytes = Vec::new();
        for (kind, body) in [(FRAME, r#"{"evt":"READY"}"#), (PING, "{}")] {
            bytes.extend(kind.to_le_bytes());
            bytes.extend((body.len() as u32).to_le_bytes());
            bytes.extend(body.as_bytes());
        }
        let rest = bytes.split_off(12);
        assert!(take_frame(&mut bytes).unwrap().is_none());
        bytes.extend(rest);
        assert_eq!(take_frame(&mut bytes).unwrap().unwrap().1["evt"], "READY");
        assert_eq!(take_frame(&mut bytes).unwrap().unwrap().0, PING);
        assert!(take_frame(&mut bytes).unwrap().is_none());
    }
}
