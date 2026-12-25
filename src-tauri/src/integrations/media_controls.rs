//! Windows media controls: the volume flyout, the lock screen, and media keys
//! on keyboards and headsets.

use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::Duration;

use souvlaki::{
    MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig,
    SeekDirection,
};
use tauri::{AppHandle, Manager};

use super::windows::show_main;
use crate::player::PlayerState;
use crate::App;

const SEEK_STEP: f64 = 10.0;

struct Update {
    song: Option<Song>,
    playing: bool,
    position: f64,
}

#[derive(Clone, PartialEq)]
struct Song {
    title: String,
    artist: String,
    album: String,
    artwork: Option<String>,
    duration: f64,
}

pub struct Controls(Sender<Update>);

impl Controls {
    pub fn update(&self, state: &PlayerState) {
        let _ = self.0.send(Update {
            song: state.track.as_ref().map(|t| Song {
                title: t.title.clone(),
                artist: t.artist.clone(),
                album: t.album.clone().unwrap_or_default(),
                artwork: t.artwork.clone(),
                duration: t.duration,
            }),
            playing: state.playing,
            position: state.position,
        });
    }
}

pub fn start(app: &AppHandle) -> Option<Controls> {
    let window = app.get_webview_window("main")?;
    let hwnd = window.hwnd().ok()?.0 as isize;
    let (sender, updates) = mpsc::channel::<Update>();
    let app = app.clone();

    // Setting artwork waits for the file system, so this gets its own thread.
    std::thread::Builder::new()
        .name("media-controls".into())
        .spawn(move || {
            let config = PlatformConfig {
                dbus_name: "audify",
                display_name: "Audify",
                hwnd: Some(hwnd as *mut std::ffi::c_void),
            };
            let mut controls = match MediaControls::new(config) {
                Ok(controls) => controls,
                Err(error) => return log::error!("media controls are unavailable: {error}"),
            };
            let handle = app.clone();
            if let Err(error) = controls.attach(move |event| on_event(&handle, event)) {
                return log::error!("media controls are unavailable: {error}");
            }
            let blank = blank_artwork(&app);
            let mut shown: Option<Song> = None;
            let mut playing = false;
            loop {
                let (update_song, position) = match updates.recv_timeout(Duration::from_secs(5)) {
                    Ok(mut update) => {
                        // Only the latest state matters, e.g. while dragging the volume.
                        while let Ok(newer) = updates.try_recv() {
                            update = newer;
                        }
                        playing = update.playing;
                        (Some(update.song), update.position)
                    }
                    Err(RecvTimeoutError::Timeout) if playing => {
                        (None, app.state::<App>().player.snapshot().position)
                    }
                    Err(RecvTimeoutError::Timeout) => continue,
                    Err(RecvTimeoutError::Disconnected) => return,
                };
                if let Some(song) = update_song {
                    if song != shown {
                        if let Some(song) = &song {
                            let artwork = song
                                .artwork
                                .as_ref()
                                .map(|id| app.state::<App>().artwork.path(id))
                                .filter(|p| p.is_file())
                                .or(blank.clone())
                                .map(|p| format!("file://{}", p.display()));
                            let mut show = |cover_url: Option<&str>| {
                                controls.set_metadata(MediaMetadata {
                                    title: Some(&song.title),
                                    artist: Some(&song.artist),
                                    album: Some(&song.album),
                                    cover_url,
                                    duration: Some(Duration::from_secs_f64(song.duration.max(0.0))),
                                })
                            };
                            // A picture Windows cannot open must not hide the title too.
                            let result = show(artwork.as_deref()).or_else(|error| {
                                log::warn!("could not show the artwork: {error}");
                                show(None)
                            });
                            if let Err(error) = result {
                                log::warn!("could not update the media controls: {error}");
                            }
                        }
                        shown = song;
                    }
                }
                let progress =
                    Some(MediaPosition(Duration::from_secs_f64(position.max(0.0))));
                let playback = match (&shown, playing) {
                    (None, _) => MediaPlayback::Stopped,
                    (_, true) => MediaPlayback::Playing { progress },
                    (_, false) => MediaPlayback::Paused { progress },
                };
                let _ = controls.set_playback(playback);
            }
        })
        .ok()?;
    Some(Controls(sender))
}

/// Shown for songs without artwork. Without it, Windows would keep showing the
/// previous song's cover.
fn blank_artwork(app: &AppHandle) -> Option<std::path::PathBuf> {
    let path = app.state::<App>().artwork.dir().join("none.png");
    if !path.is_file() {
        std::fs::write(&path, include_bytes!("../../icons/128x128@2x.png")).ok()?;
    }
    Some(path)
}

fn on_event(app: &AppHandle, event: MediaControlEvent) {
    let player = app.state::<App>().player.clone();
    match event {
        MediaControlEvent::Play => player.play(),
        MediaControlEvent::Pause | MediaControlEvent::Stop => player.pause(),
        MediaControlEvent::Toggle => player.toggle(),
        MediaControlEvent::Next => player.next(),
        MediaControlEvent::Previous => player.previous(),
        MediaControlEvent::Seek(direction) => player.seek_by(match direction {
            SeekDirection::Forward => SEEK_STEP,
            SeekDirection::Backward => -SEEK_STEP,
        }),
        MediaControlEvent::SeekBy(direction, amount) => player.seek_by(match direction {
            SeekDirection::Forward => amount.as_secs_f64(),
            SeekDirection::Backward => -amount.as_secs_f64(),
        }),
        MediaControlEvent::SetPosition(MediaPosition(position)) => {
            player.seek(position.as_secs_f64())
        }
        MediaControlEvent::SetVolume(volume) => player.set_volume(volume),
        MediaControlEvent::Raise => show_main(app),
        MediaControlEvent::Quit => app.exit(0),
        _ => {}
    }
}
