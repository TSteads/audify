//! The engine thread: decodes ahead of the sound card, joins songs together,
//! and reports what is audible.
//!
//! Decoding runs up to a second ahead of what is heard. `segments` records
//! which song each stretch of output belongs to, so the reported song and
//! position always match the speakers, not the decoder.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use cpal::traits::StreamTrait;
use parking_lot::Mutex;

use super::decoder::{DecodeError, TrackDecoder};
use super::equaliser::{Tone, BANDS};
use super::output::{self, Output};
pub use super::output::{devices as output_devices, DeviceInfo};
use super::Frame;

const BLOCK: usize = 1024;
/// Open the next song this long before it is needed.
const PRELOAD_SECONDS: f64 = 8.0;
/// Pause between songs when gapless playback is off.
const GAP_SECONDS: f64 = 1.0;
/// Fade applied where playback starts mid-song, to avoid a click.
const FADE_IN_SECONDS: f64 = 0.006;

/// Identifies one request to play a song. The same song played twice gets two
/// tokens, so late events can never be attributed to the wrong playback.
pub type Token = u64;

#[derive(Clone, Debug)]
pub struct Song {
    pub token: Token,
    pub path: PathBuf,
}

pub enum Command {
    /// Replaces whatever is playing.
    Play { song: Song, position: f64, paused: bool },
    /// Sets the song to continue with, or none to stop at the end.
    SetNext(Option<Song>),
    Resume,
    Pause,
    Stop,
    Seek(f64),
    SetVolume(f32),
    /// How much louder each band is, in decibels.
    SetEqualiser([f32; BANDS]),
    SetCrossfade(f64),
    SetGapless(bool),
    SetDevice(Option<String>),
}

#[derive(Debug)]
pub enum Event {
    /// The song became audible.
    Started(Token),
    /// The song finished and nothing follows it.
    Ended(Token),
    Failed { token: Token, missing: bool, message: String },
    /// Playback stopped because there is no working output device.
    DeviceFailed(String),
    /// The chosen device is gone; the default one is used instead.
    DeviceFellBack,
}

/// What is audible right now.
#[derive(Clone, Copy, Debug, Default)]
pub struct Audible {
    pub token: Token,
    pub position: f64,
}

pub struct Engine {
    commands: Sender<Command>,
    audible: Arc<Mutex<Audible>>,
}

impl Engine {
    pub fn start(events: impl Fn(Event) + Send + 'static) -> Self {
        let (commands, receiver) = mpsc::channel();
        let audible = Arc::new(Mutex::new(Audible::default()));
        let worker = Worker {
            events: Box::new(events),
            audible: audible.clone(),
            output: None,
            device: None,
            volume: 0.4,
            tone: Arc::default(),
            crossfade: 0.0,
            gapless: true,
            playing: false,
            silent_since: None,
            stream_paused: false,
            current: None,
            next: None,
            fade: None,
            segments: VecDeque::new(),
            written: 0,
            announced: None,
            ended: false,
            last_device_check: Instant::now(),
            opened_at: Instant::now(),
            quick_failures: 0,
        };
        std::thread::Builder::new()
            .name("audio-engine".into())
            .spawn(move || worker.run(receiver))
            .expect("the audio thread could not be started");
        Self { commands, audible }
    }

    pub fn send(&self, command: Command) {
        // Only fails when the app is shutting down.
        let _ = self.commands.send(command);
    }

    pub fn audible(&self) -> Audible {
        *self.audible.lock()
    }
}

struct Active {
    song: Song,
    decoder: TrackDecoder,
}

// There is only ever one of these.
#[allow(clippy::large_enum_variant)]
enum Next {
    /// Known, but not opened yet.
    Waiting(Song),
    Ready(Active),
}

/// The outgoing song during a crossfade.
struct Fade {
    from: Active,
    total: usize,
    done: usize,
}

struct Segment {
    /// First output frame of this stretch.
    start: u64,
    song: Song,
    /// Position within the song at `start`.
    offset: f64,
}

struct Worker {
    events: Box<dyn Fn(Event) + Send>,
    audible: Arc<Mutex<Audible>>,
    output: Option<Output>,
    device: Option<String>,
    volume: f32,
    tone: Arc<Tone>,
    crossfade: f64,
    gapless: bool,
    playing: bool,
    silent_since: Option<Instant>,
    stream_paused: bool,

    current: Option<Active>,
    next: Option<Next>,
    fade: Option<Fade>,
    segments: VecDeque<Segment>,
    /// Frames written to the current output so far.
    written: u64,
    /// The song last reported as started.
    announced: Option<Token>,
    /// The end was already reported.
    ended: bool,
    last_device_check: Instant,
    opened_at: Instant,
    quick_failures: u32,
}

impl Worker {
    fn run(mut self, commands: Receiver<Command>) {
        loop {
            // Idle costs next to nothing; while playing, wake often enough to
            // keep the buffer full and the position fresh.
            let wait = if self.playing && self.output.is_some() {
                Duration::from_millis(20)
            } else if self.output.is_some() && !self.stream_paused {
                Duration::from_millis(100)
            } else {
                Duration::from_secs(3600)
            };
            match commands.recv_timeout(wait) {
                Ok(command) => {
                    self.handle(command);
                    while let Ok(command) = commands.try_recv() {
                        self.handle(command);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            self.watch_device();
            self.fill();
            self.report();
            self.rest();
        }
    }

    fn emit(&self, event: Event) {
        (self.events)(event);
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::Play { song, position, paused } => self.play(song, position, paused),
            Command::SetNext(song) => self.next = song.map(Next::Waiting),
            Command::Resume => self.set_playing(true),
            Command::Pause => self.set_playing(false),
            Command::Stop => {
                self.playing = false;
                self.apply_playing();
                self.clear();
            }
            Command::Seek(seconds) => self.seek(seconds),
            Command::SetVolume(volume) => {
                self.volume = volume;
                if let Some(output) = &self.output {
                    output.shared.volume.store(volume.to_bits(), Ordering::Relaxed);
                }
            }
            Command::SetEqualiser(gains) => self.tone.set(gains),
            Command::SetCrossfade(seconds) => self.crossfade = seconds,
            Command::SetGapless(gapless) => self.gapless = gapless,
            Command::SetDevice(device) => {
                if self.device != device {
                    self.device = device;
                    if self.output.is_some() {
                        self.reopen();
                    }
                }
            }
        }
    }

    /// Opens the output if needed. Returns false when there is no usable device.
    fn ensure_output(&mut self) -> bool {
        if self.output.is_some() {
            return true;
        }
        match Output::open(self.device.as_deref(), self.volume, self.tone.clone()) {
            Ok(output) => {
                if output.fell_back {
                    self.emit(Event::DeviceFellBack);
                }
                self.output = Some(output);
                self.stream_paused = false;
                self.silent_since = None;
                self.written = 0;
                self.last_device_check = Instant::now();
                self.opened_at = Instant::now();
                self.apply_playing();
                true
            }
            Err(message) => {
                log::error!("no audio output: {message}");
                self.playing = false;
                self.emit(Event::DeviceFailed(message));
                false
            }
        }
    }

    fn rate(&self) -> f64 {
        self.output.as_ref().map_or(48_000.0, |o| f64::from(o.rate))
    }

    fn clear(&mut self) {
        self.current = None;
        self.next = None;
        self.fade = None;
        self.segments.clear();
        self.announced = None;
        self.ended = false;
        self.flush();
        *self.audible.lock() = Audible::default();
    }

    /// Discards everything that was decoded but not heard yet.
    fn flush(&mut self) {
        if let Some(output) = &self.output {
            output.shared.flush_to.store(self.written, Ordering::Release);
        }
    }

    fn open(&self, song: Song) -> Result<Active, (Song, DecodeError)> {
        match TrackDecoder::open(&song.path, self.rate() as u32, self.gapless) {
            Ok(decoder) => Ok(Active { song, decoder }),
            Err(error) => Err((song, error)),
        }
    }

    fn fail(&self, token: Token, error: DecodeError) {
        log::warn!("cannot play song: {error}");
        self.emit(Event::Failed {
            token,
            missing: matches!(error, DecodeError::Missing),
            message: error.to_string(),
        });
    }

    fn play(&mut self, song: Song, position: f64, paused: bool) {
        self.clear();
        self.playing = !paused;
        *self.audible.lock() = Audible { token: song.token, position };
        if !self.ensure_output() {
            return;
        }
        self.apply_playing();
        match self.open(song) {
            Ok(mut active) => {
                let mut offset = 0.0;
                if position > 0.0 {
                    match active.decoder.seek(position) {
                        Ok(actual) => offset = actual,
                        Err(error) => return self.fail(active.song.token, error),
                    }
                }
                self.push_segment(active.song.clone(), offset);
                self.current = Some(active);
            }
            Err((song, error)) => self.fail(song.token, error),
        }
    }

    fn push_segment(&mut self, song: Song, offset: f64) {
        self.segments.push_back(Segment { start: self.written, song, offset });
    }

    fn set_playing(&mut self, playing: bool) {
        self.playing = playing;
        if playing {
            // After a device failure, pick up where the song was.
            if self.output.is_none() && !self.segments.is_empty() {
                self.reopen();
            } else if !self.ensure_output() {
                return;
            }
        }
        self.apply_playing();
    }

    fn apply_playing(&mut self) {
        let Some(output) = &self.output else { return };
        output.shared.playing.store(self.playing, Ordering::Release);
        if self.playing {
            self.silent_since = None;
            if self.stream_paused {
                match output.stream.play() {
                    Ok(()) => self.stream_paused = false,
                    Err(_) => output.shared.broken.store(true, Ordering::Release),
                }
            }
        }
    }

    /// Releases the sound card a moment after pausing.
    fn rest(&mut self) {
        let Some(output) = &self.output else { return };
        if self.playing || self.stream_paused || !output.shared.silent.load(Ordering::Acquire) {
            return;
        }
        let since = *self.silent_since.get_or_insert_with(Instant::now);
        if since.elapsed() > Duration::from_millis(400) && output.stream.pause().is_ok() {
            self.stream_paused = true;
        }
    }

    /// The segment that is audible now.
    fn audible_index(&self) -> Option<usize> {
        let consumed = self.output.as_ref()?.shared.consumed.load(Ordering::Acquire);
        let last = self.segments.iter().rposition(|s| s.start <= consumed);
        // While stale audio is being skipped, the newest request counts.
        last.or(if self.segments.is_empty() { None } else { Some(0) })
    }

    fn position_in(&self, index: usize) -> f64 {
        let segment = &self.segments[index];
        let consumed = self
            .output
            .as_ref()
            .map_or(segment.start, |o| o.shared.consumed.load(Ordering::Acquire));
        segment.offset + consumed.saturating_sub(segment.start) as f64 / self.rate()
    }

    fn seek(&mut self, seconds: f64) {
        let Some(index) = self.audible_index() else { return };
        let song = self.segments[index].song.clone();

        // The decoder may already be on the following song. If so, that one
        // goes back to being next.
        let mut active = match self.current.take() {
            Some(active) if active.song.token == song.token => active,
            other => {
                if let Some(ahead) = other {
                    self.next = Some(Next::Waiting(ahead.song));
                }
                match self.fade.take().map(|f| f.from) {
                    Some(from) if from.song.token == song.token => from,
                    _ => match self.open(song.clone()) {
                        Ok(active) => active,
                        Err((song, error)) => return self.fail(song.token, error),
                    },
                }
            }
        };
        self.fade = None;
        self.segments.clear();
        self.ended = false;
        self.flush();
        match active.decoder.seek(seconds) {
            Ok(actual) => {
                self.push_segment(song.clone(), actual);
                *self.audible.lock() = Audible { token: song.token, position: actual };
                self.current = Some(active);
            }
            Err(error) => self.fail(song.token, error),
        }
    }

    /// Follows device changes: unplugged headphones, a new Windows default, or
    /// a different choice in the settings.
    fn watch_device(&mut self) {
        let Some(output) = &self.output else { return };
        let broken = output.shared.broken.load(Ordering::Acquire);
        let mut changed = false;
        if !broken && self.last_device_check.elapsed() > Duration::from_secs(2) {
            self.last_device_check = Instant::now();
            // With a chosen device this also returns to it once it is back.
            let wanted = match (&self.device, output.fell_back) {
                (Some(id), true) => {
                    output::devices().into_iter().map(|d| d.id).find(|d| d == id)
                }
                (Some(_), false) => None,
                (None, _) => output::default_device_id(),
            };
            changed = wanted.is_some_and(|id| id != output.device_id);
        }
        if broken {
            // A device that keeps failing right away must not be retried forever.
            let quick = self.opened_at.elapsed() < Duration::from_secs(2);
            self.quick_failures = if quick { self.quick_failures + 1 } else { 0 };
            if self.quick_failures >= 4 {
                self.quick_failures = 0;
                return self.give_up_on_device();
            }
        }
        if broken || changed {
            log::info!("switching audio output (broken: {broken})");
            self.reopen();
        }
    }

    fn give_up_on_device(&mut self) {
        if let Some(index) = self.audible_index() {
            let song = self.segments[index].song.clone();
            let offset = self.position_in(index);
            self.segments.clear();
            self.segments.push_back(Segment { start: 0, song, offset });
        }
        self.output = None;
        self.current = None;
        self.fade = None;
        self.playing = false;
        self.emit(Event::DeviceFailed("The output device stopped responding".into()));
    }

    /// Reopens the output and continues the audible song at the same position.
    fn reopen(&mut self) {
        let resume = self
            .audible_index()
            .or(if self.segments.is_empty() { None } else { Some(0) })
            .map(|i| (self.segments[i].song.clone(), self.position_in(i)));
        // Anything decoded past the audible song becomes "next" again.
        if let (Some((song, _)), Some(active)) = (&resume, &self.current) {
            if active.song.token != song.token {
                self.next = Some(Next::Waiting(active.song.clone()));
            }
        }
        if let Some(Next::Ready(active)) = self.next.take_if(|n| matches!(n, Next::Ready(_))) {
            // Decoders are tied to the old sample rate.
            self.next = Some(Next::Waiting(active.song));
        }
        self.output = None;
        self.current = None;
        self.fade = None;
        self.segments.clear();
        self.written = 0;

        let opened = self.ensure_output();
        let Some((song, position)) = resume else { return };
        if !opened {
            // Remember the spot, so pressing play can continue from here.
            self.segments.push_back(Segment { start: 0, song, offset: position });
            return;
        }
        match self.open(song) {
            Ok(mut active) => match active.decoder.seek(position) {
                Ok(actual) => {
                    self.push_segment(active.song.clone(), actual);
                    self.current = Some(active);
                }
                Err(error) => self.fail(active.song.token, error),
            },
            Err((song, error)) => self.fail(song.token, error),
        }
    }

    /// Decodes until the buffer is full.
    fn fill(&mut self) {
        let mut block = [[0.0f32; 2]; BLOCK];
        loop {
            let Some(output) = &self.output else { return };
            if output.producer.slots() < BLOCK || self.current.is_none() {
                return;
            }
            self.prepare_next();
            self.maybe_start_crossfade();

            let fresh = self.segments.back().is_some_and(|s| s.start == self.written && s.offset > 0.0);
            let count = self.render(&mut block);
            if count == 0 {
                if !self.advance() {
                    return;
                }
                continue;
            }
            if fresh {
                let ramp = (FADE_IN_SECONDS * self.rate()) as usize;
                for (i, frame) in block[..count.min(ramp)].iter_mut().enumerate() {
                    *frame = frame.map(|s| s * i as f32 / ramp as f32);
                }
            }
            self.write(&block[..count]);
        }
    }

    fn write(&mut self, frames: &[Frame]) {
        if let Some(output) = &mut self.output {
            let (written, _) = output.producer.push_partial_slice(frames);
            self.written += written.len() as u64;
        }
    }

    fn prepare_next(&mut self) {
        let near_end = match self.current.as_ref().and_then(|c| c.decoder.remaining()) {
            Some(left) => left < self.crossfade + PRELOAD_SECONDS,
            None => true,
        };
        if near_end {
            self.open_next();
        }
    }

    fn open_next(&mut self) {
        if let Some(Next::Waiting(song)) = self.next.take_if(|n| matches!(n, Next::Waiting(_))) {
            match self.open(song) {
                Ok(active) => self.next = Some(Next::Ready(active)),
                Err((song, error)) => self.fail(song.token, error),
            }
        }
    }

    fn maybe_start_crossfade(&mut self) {
        if self.crossfade <= 0.0 || self.fade.is_some() {
            return;
        }
        let (Some(current), Some(Next::Ready(next))) = (&self.current, &self.next) else { return };
        let (Some(left), Some(length)) = (current.decoder.remaining(), current.decoder.duration())
        else {
            return;
        };
        // Short songs get a shorter fade, so they are never all fade.
        let seconds = self
            .crossfade
            .min(length / 3.0)
            .min(next.decoder.duration().unwrap_or(f64::MAX) / 3.0);
        if left > seconds || left <= 0.0 {
            return;
        }
        let total = (left * self.rate()) as usize;
        let Some(Next::Ready(next)) = self.next.take() else { return };
        self.push_segment(next.song.clone(), 0.0);
        if let Some(from) = self.current.replace(next) {
            self.fade = Some(Fade { from, total: total.max(1), done: 0 });
        }
    }

    /// Produces the next block, mixing two songs during a crossfade.
    fn render(&mut self, block: &mut [Frame]) -> usize {
        let Some(current) = &mut self.current else { return 0 };
        let count = match current.decoder.read(block) {
            Ok(count) => count,
            Err(error) => {
                // Damage in the middle of a file ends the song early.
                log::warn!("stopped decoding early: {error}");
                current.decoder.abort();
                0
            }
        };
        if let Some(fade) = &mut self.fade {
            let mut outgoing = [[0.0f32; 2]; BLOCK];
            // An error while fading out just means it fades out sooner.
            fade.from.decoder.read(&mut outgoing[..count]).unwrap_or(0);
            for (frame, old) in block[..count].iter_mut().zip(&outgoing) {
                let t = (fade.done as f32 / fade.total as f32).min(1.0);
                // Equal-power curves keep the loudness steady.
                let (up, down) = (t * std::f32::consts::FRAC_PI_2).sin_cos();
                frame[0] = frame[0] * up + old[0] * down;
                frame[1] = frame[1] * up + old[1] * down;
                fade.done += 1;
            }
            if fade.done >= fade.total {
                self.fade = None;
            }
        }
        count
    }

    /// Moves on to the next song once the current one is fully decoded.
    fn advance(&mut self) -> bool {
        if self.current.is_none() {
            return false;
        }
        self.open_next();
        let Some(Next::Ready(next)) = self.next.take() else {
            // Keep the finished decoder: a next song may still be set.
            return false;
        };
        self.fade = None;
        if !self.gapless {
            let silence = vec![[0.0; 2]; (GAP_SECONDS * self.rate()) as usize / 4];
            for _ in 0..4 {
                // The buffer may be nearly full; whatever fits is enough.
                self.write(&silence);
            }
        }
        self.push_segment(next.song.clone(), 0.0);
        self.current = Some(next);
        self.ended = false;
        true
    }

    /// Publishes the audible position and song changes.
    fn report(&mut self) {
        let Some(index) = self.audible_index() else { return };
        let Some(output) = &self.output else { return };
        let consumed = output.shared.consumed.load(Ordering::Acquire);
        let started = consumed > self.segments[index].start;
        let position = self.position_in(index);
        let token = self.segments[index].song.token;
        *self.audible.lock() = Audible { token, position };
        self.segments.drain(..index);

        if started && self.announced != Some(token) {
            self.announced = Some(token);
            self.emit(Event::Started(token));
        }
        // Everything has been decoded and heard, and nothing follows.
        let drained = self.current.as_ref().is_some_and(|c| {
            c.song.token == token && c.decoder.finished() && consumed >= self.written
        });
        if drained && started && self.next.is_none() && !self.ended {
            self.ended = true;
            self.playing = false;
            self.apply_playing();
            self.emit(Event::Ended(token));
        }
    }
}

#[cfg(test)]
mod tests {
    //! These run against the real sound card, silently, and are skipped on
    //! machines without one (such as CI runners).
    use super::*;
    use std::io::Write;

    fn wav(dir: &std::path::Path, name: &str, seconds: f64, rate: u32) -> PathBuf {
        let path = dir.join(name);
        let samples = (seconds * f64::from(rate)) as u32;
        let mut file = std::io::BufWriter::new(std::fs::File::create(&path).unwrap());
        file.write_all(b"RIFF").unwrap();
        file.write_all(&(36 + samples * 2).to_le_bytes()).unwrap();
        file.write_all(b"WAVEfmt \x10\0\0\0\x01\0\x01\0").unwrap();
        file.write_all(&rate.to_le_bytes()).unwrap();
        file.write_all(&(rate * 2).to_le_bytes()).unwrap();
        file.write_all(b"\x02\0\x10\0data").unwrap();
        file.write_all(&(samples * 2).to_le_bytes()).unwrap();
        for i in 0..samples {
            file.write_all(&((i % 100) as i16 * 50).to_le_bytes()).unwrap();
        }
        path
    }

    struct Rig {
        engine: Engine,
        events: Receiver<Event>,
        dir: tempfile::TempDir,
    }

    impl Rig {
        fn new() -> Option<Self> {
            output::default_device_id()?;
            let (tx, events) = mpsc::channel();
            let engine = Engine::start(move |event| drop(tx.send(event)));
            engine.send(Command::SetVolume(0.0));
            Some(Self { engine, events, dir: tempfile::tempdir().unwrap() })
        }
        fn song(&self, token: Token, seconds: f64, rate: u32) -> Song {
            Song { token, path: wav(self.dir.path(), &format!("{token}.wav"), seconds, rate) }
        }
        fn expect(&self) -> Event {
            self.events.recv_timeout(Duration::from_secs(6)).expect("an engine event")
        }
    }

    #[test]
    fn plays_through_to_the_next_song_and_ends() {
        let Some(rig) = Rig::new() else { return };
        let begin = Instant::now();
        rig.engine.send(Command::Play { song: rig.song(1, 1.5, 44_100), position: 0.0, paused: false });
        rig.engine.send(Command::SetNext(Some(rig.song(2, 1.5, 48_000))));
        assert!(matches!(rig.expect(), Event::Started(1)));
        assert!(matches!(rig.expect(), Event::Started(2)));
        assert!(matches!(rig.expect(), Event::Ended(2)));
        let took = begin.elapsed().as_secs_f64();
        assert!((2.8..4.0).contains(&took), "took {took}");
    }

    #[test]
    fn crossfade_overlaps_songs() {
        let Some(rig) = Rig::new() else { return };
        rig.engine.send(Command::SetCrossfade(1.0));
        let begin = Instant::now();
        rig.engine.send(Command::Play { song: rig.song(1, 3.0, 48_000), position: 0.0, paused: false });
        rig.engine.send(Command::SetNext(Some(rig.song(2, 3.0, 48_000))));
        assert!(matches!(rig.expect(), Event::Started(1)));
        assert!(matches!(rig.expect(), Event::Started(2)));
        let took = begin.elapsed().as_secs_f64();
        assert!((1.8..2.6).contains(&took), "second song started after {took}");
        assert!(matches!(rig.expect(), Event::Ended(2)));
    }

    #[test]
    fn seeks_pauses_and_reports_problems() {
        let Some(rig) = Rig::new() else { return };
        rig.engine.send(Command::Play { song: rig.song(1, 30.0, 44_100), position: 10.0, paused: false });
        assert!(matches!(rig.expect(), Event::Started(1)));
        assert!((10.0..11.0).contains(&rig.engine.audible().position));
        rig.engine.send(Command::Seek(20.0));
        std::thread::sleep(Duration::from_millis(300));
        assert!((20.0..21.0).contains(&rig.engine.audible().position));

        rig.engine.send(Command::Pause);
        std::thread::sleep(Duration::from_millis(700));
        let paused = rig.engine.audible().position;
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(rig.engine.audible().position, paused);
        rig.engine.send(Command::Seek(5.0));
        rig.engine.send(Command::Resume);
        std::thread::sleep(Duration::from_millis(500));
        assert!((5.1..6.0).contains(&rig.engine.audible().position));

        let gone = Song { token: 9, path: rig.dir.path().join("gone.mp3") };
        rig.engine.send(Command::Play { song: gone, position: 0.0, paused: false });
        assert!(matches!(rig.expect(), Event::Failed { token: 9, missing: true, .. }));
    }
}
