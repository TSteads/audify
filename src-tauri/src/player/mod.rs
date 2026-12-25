//! Connects the queue, the library and the audio engine.

pub mod queue;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

use crate::audio::engine::{Audible, Command, Engine, Event, Song, Token};
use crate::db::{now_ms, Db};
use crate::error::Result;
use crate::library::{queries, store, Track};
use crate::settings::Settings;
use queue::{Item, Queue, Repeat, Uid};

/// "Previous" restarts the song once it has played for this long.
const RESTART_AFTER: f64 = 3.0;
/// A song counts as played after this many seconds, or half its length.
const PLAYED_AFTER: f64 = 10.0;
const SAVE_KEY: &str = "player";

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerState {
    pub playing: bool,
    pub track: Option<Track>,
    pub uid: Option<Uid>,
    pub position: f64,
    pub duration: f64,
    pub volume: f64,
    pub muted: bool,
    pub shuffle: bool,
    pub repeat: Repeat,
    /// What the queue was started from, e.g. an album. Opaque to the backend.
    pub context: Option<serde_json::Value>,
    pub has_next: bool,
    pub queue_length: usize,
    /// Changes whenever the queue does.
    pub queue_version: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueView {
    pub items: Vec<Item>,
    pub index: usize,
}

/// Things other parts of the app react to.
#[derive(Clone, Debug)]
pub enum Notice {
    State(Box<PlayerState>),
    /// A different song became audible.
    SongStarted(Box<Track>),
    /// A song was added to the history.
    Played(i64),
    /// The song's file turned out to be missing.
    Missing(i64),
    Problem(String),
}

type Listener = Box<dyn Fn(Notice) + Send + Sync>;

/// What survives a restart.
#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Saved {
    queue: Queue,
    position: f64,
    volume: Option<f64>,
    muted: bool,
    context: Option<serde_json::Value>,
}

struct Loaded {
    token: Token,
    uid: Uid,
}

struct State {
    queue: Queue,
    context: Option<serde_json::Value>,
    playing: bool,
    volume: f64,
    muted: bool,
    tokens: Token,
    /// The song the engine was told to play.
    loaded: Option<Loaded>,
    /// The song the engine was told to continue with.
    upcoming: Option<Loaded>,
    /// Queue entries that failed to play, so they are not tried again.
    failed: HashSet<Uid>,
    /// Position to resume from before anything was sent to the engine.
    pending_position: Option<f64>,
    listened: f64,
    counted: bool,
    auto_continue: bool,
    remember_position: bool,
    queue_version: u64,
    unsaved: bool,
}

pub struct Player {
    db: Arc<Db>,
    engine: Engine,
    state: Mutex<State>,
    listener: OnceLock<Listener>,
}

impl Player {
    pub fn new(db: Arc<Db>, settings: &Settings) -> Arc<Self> {
        let mut saved: Saved = db
            .get_state(SAVE_KEY)
            .ok()
            .flatten()
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default();

        // Songs may have been removed since.
        let existing: HashSet<i64> = {
            let ids: Vec<i64> = saved.queue.items().iter().map(|i| i.track_id).collect();
            queries::tracks(&db.lock(), &ids)
                .map(|tracks| tracks.iter().map(|t| t.id).collect())
                .unwrap_or_default()
        };
        if saved.queue.remove(|i| existing.contains(&i.track_id)) {
            saved.position = 0.0;
        }
        match settings.default_shuffle.as_str() {
            "on" => saved.queue.set_shuffle(true),
            "off" => saved.queue.set_shuffle(false),
            _ => {}
        }
        match settings.default_repeat.as_str() {
            "off" => saved.queue.repeat = Repeat::Off,
            "all" => saved.queue.repeat = Repeat::All,
            "one" => saved.queue.repeat = Repeat::One,
            _ => {}
        }
        let volume = saved
            .volume
            .filter(|_| settings.remember_volume)
            .unwrap_or(settings.default_volume)
            .clamp(0.0, 1.0);

        // Events are handled on their own thread, so the audio thread never
        // waits for the database.
        let (tx, events) = mpsc::channel();
        let engine = Engine::start(move |event| drop(tx.send(event)));
        let player = Arc::new(Self {
            db,
            engine,
            state: Mutex::new(State {
                pending_position: Some(if settings.remember_position { saved.position } else { 0.0 }),
                queue: saved.queue,
                context: saved.context,
                playing: false,
                volume,
                muted: saved.muted && settings.remember_volume,
                tokens: 0,
                loaded: None,
                upcoming: None,
                failed: HashSet::new(),
                listened: 0.0,
                counted: false,
                auto_continue: settings.auto_continue,
                remember_position: settings.remember_position,
                queue_version: 1,
                unsaved: false,
            }),
            listener: OnceLock::new(),
        });
        player.apply_settings(settings);
        player.send_volume(&player.state.lock());

        let weak = Arc::downgrade(&player);
        std::thread::Builder::new()
            .name("player".into())
            .spawn(move || {
                let mut last_tick = Instant::now();
                let mut last_save = Instant::now();
                loop {
                    let event = events.recv_timeout(Duration::from_secs(1));
                    let Some(player) = weak.upgrade() else { return };
                    match event {
                        Ok(event) => player.on_event(event),
                        Err(RecvTimeoutError::Timeout) => {}
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                    let elapsed = last_tick.elapsed().as_secs_f64();
                    if elapsed >= 0.9 {
                        last_tick = Instant::now();
                        player.tick(elapsed.min(5.0));
                        if last_save.elapsed() > Duration::from_secs(5) {
                            last_save = Instant::now();
                            player.save_if_needed();
                        }
                    }
                }
            })
            .expect("the player thread could not be started");
        player
    }

    pub fn set_listener(&self, listener: impl Fn(Notice) + Send + Sync + 'static) {
        let _ = self.listener.set(Box::new(listener));
    }

    fn notify(&self, notice: Notice) {
        if let Some(listener) = self.listener.get() {
            listener(notice);
        }
    }

    pub fn apply_settings(&self, settings: &Settings) {
        self.engine.send(Command::SetDevice(settings.output_device.clone()));
        self.engine.send(Command::SetCrossfade(settings.crossfade));
        self.engine.send(Command::SetGapless(settings.gapless));
        let mut state = self.state.lock();
        state.remember_position = settings.remember_position;
        if state.auto_continue != settings.auto_continue {
            state.auto_continue = settings.auto_continue;
            self.sync_next(&mut state);
        }
    }

    // ---- State -----------------------------------------------------------

    fn position(&self, state: &State) -> f64 {
        let Audible { token, position } = self.engine.audible();
        match (&state.loaded, state.pending_position) {
            (_, Some(pending)) => pending,
            (Some(loaded), None) if loaded.token == token => position,
            _ => 0.0,
        }
    }

    pub fn snapshot(&self) -> PlayerState {
        let state = self.state.lock();
        self.snapshot_of(&state)
    }

    fn snapshot_of(&self, state: &State) -> PlayerState {
        let item = state.queue.current();
        let track = item.and_then(|i| queries::track(&self.db.lock(), i.track_id).ok().flatten());
        let duration = track.as_ref().map_or(0.0, |t| t.duration);
        PlayerState {
            playing: state.playing,
            uid: item.map(|i| i.uid),
            position: self.position(state).min(duration.max(0.0)),
            duration,
            track,
            volume: state.volume,
            muted: state.muted,
            shuffle: state.queue.shuffle,
            repeat: state.queue.repeat,
            context: state.context.clone(),
            has_next: state.queue.next(false, &state.failed).is_some(),
            queue_length: state.queue.items().len(),
            queue_version: state.queue_version,
        }
    }

    /// Finishes a change: tells listeners, and marks the state for saving.
    fn publish(&self, mut state: parking_lot::MutexGuard<State>) {
        state.unsaved = true;
        let snapshot = self.snapshot_of(&state);
        drop(state);
        self.notify(Notice::State(Box::new(snapshot)));
    }

    /// Sends the current state again, e.g. after a song was edited.
    pub fn refresh(&self) {
        let snapshot = self.snapshot();
        self.notify(Notice::State(Box::new(snapshot)));
    }

    pub fn queue_view(&self) -> QueueView {
        let state = self.state.lock();
        QueueView { items: state.queue.items().to_vec(), index: state.queue.index() }
    }

    fn save_if_needed(&self) {
        let playing = {
            let mut state = self.state.lock();
            let unsaved = std::mem::take(&mut state.unsaved);
            state.playing || unsaved
        };
        if playing {
            self.save();
        }
    }

    pub fn save(&self) {
        let json = {
            let state = self.state.lock();
            serde_json::to_string(&Saved {
                queue: state.queue.clone(),
                position: self.position(&state),
                volume: Some(state.volume),
                muted: state.muted,
                context: state.context.clone(),
            })
        };
        match json.map_err(Into::into).and_then(|json| self.db.set_state(SAVE_KEY, &json)) {
            Ok(()) => {}
            Err(error) => log::error!("could not save the queue: {error}"),
        }
    }

    // ---- Talking to the engine -------------------------------------------

    fn song(&self, state: &mut State, item: &Item) -> Option<Song> {
        let path: String = self
            .db
            .lock()
            .query_row("SELECT path FROM tracks WHERE id = ?", [item.track_id], |r| r.get(0))
            .ok()?;
        state.tokens += 1;
        Some(Song { token: state.tokens, path: PathBuf::from(path) })
    }

    /// Loads the queue's current song into the engine.
    fn load(&self, state: &mut State, play: bool, position: f64) {
        state.pending_position = None;
        state.listened = 0.0;
        state.counted = false;
        state.upcoming = None;
        let Some(item) = state.queue.current().cloned() else {
            state.loaded = None;
            state.playing = false;
            self.engine.send(Command::Stop);
            return;
        };
        let Some(song) = self.song(state, &item) else { return };
        state.playing = play;
        state.loaded = Some(Loaded { token: song.token, uid: item.uid });
        self.engine.send(Command::Play { song, position, paused: !play });
        self.sync_next(state);
    }

    /// Keeps the engine informed about what follows the current song.
    fn sync_next(&self, state: &mut State) {
        if state.loaded.is_none() {
            return;
        }
        let next = if state.auto_continue || state.queue.repeat == Repeat::One {
            state.queue.next(true, &state.failed).cloned()
        } else {
            None
        };
        match next {
            Some(item) if state.upcoming.as_ref().is_some_and(|u| u.uid == item.uid) => {}
            Some(item) => {
                let song = self.song(state, &item);
                state.upcoming =
                    song.as_ref().map(|s| Loaded { token: s.token, uid: item.uid });
                self.engine.send(Command::SetNext(song));
            }
            None => {
                state.upcoming = None;
                self.engine.send(Command::SetNext(None));
            }
        }
    }

    fn on_event(&self, event: Event) {
        match event {
            Event::Started(token) => {
                let mut state = self.state.lock();
                if state.upcoming.as_ref().is_some_and(|u| u.token == token) {
                    // The engine moved on by itself.
                    let upcoming = state.upcoming.take().expect("checked above");
                    if !state.queue.jump(upcoming.uid) {
                        // It was removed from the queue at the last moment.
                        self.load(&mut state, true, 0.0);
                        return self.publish(state);
                    }
                    state.loaded = Some(upcoming);
                    state.listened = 0.0;
                    state.counted = false;
                    self.sync_next(&mut state);
                } else if state.loaded.as_ref().is_none_or(|l| l.token != token) {
                    return; // Left over from an earlier request.
                }
                let track_id = state.queue.current().map(|i| i.track_id);
                self.publish(state);
                if let Some(id) = track_id {
                    let conn = self.db.lock();
                    let recovered = store::set_missing(&conn, id, false).unwrap_or(false);
                    let track = queries::track(&conn, id).ok().flatten();
                    drop(conn);
                    if recovered {
                        self.notify(Notice::Missing(id));
                    }
                    if let Some(track) = track {
                        self.notify(Notice::SongStarted(Box::new(track)));
                    }
                }
            }
            Event::Ended(token) => {
                let mut state = self.state.lock();
                if state.loaded.as_ref().is_none_or(|l| l.token != token) {
                    return;
                }
                let next = state.queue.next(true, &state.failed).map(|i| i.uid);
                match next {
                    Some(uid) => {
                        let play = state.auto_continue || state.queue.repeat == Repeat::One;
                        state.queue.jump(uid);
                        self.load(&mut state, play, 0.0);
                    }
                    None => self.load(&mut state, false, 0.0),
                }
                self.publish(state);
            }
            Event::Failed { token, missing, message } => self.on_failure(token, missing, &message),
            Event::DeviceFailed(message) => {
                let mut state = self.state.lock();
                state.playing = false;
                self.publish(state);
                self.notify(Notice::Problem(format!("Playback stopped. {message}.")));
            }
            Event::DeviceFellBack => self.notify(Notice::Problem(
                "Your chosen output device is not available, so the Windows default is used.".into(),
            )),
        }
    }

    fn on_failure(&self, token: Token, missing: bool, message: &str) {
        let mut state = self.state.lock();
        let is_current = state.loaded.as_ref().is_some_and(|l| l.token == token);
        let uid = match (&state.loaded, &state.upcoming) {
            (Some(l), _) if l.token == token => l.uid,
            (_, Some(u)) if u.token == token => u.uid,
            _ => return,
        };
        state.failed.insert(uid);
        let track_id = state.queue.position(uid).map(|i| state.queue.items()[i].track_id);
        let track = track_id.and_then(|id| queries::track(&self.db.lock(), id).ok().flatten());

        if is_current {
            let resume = state.playing;
            let next = state.queue.next(false, &state.failed).map(|i| i.uid);
            match next {
                Some(uid) if resume => {
                    state.queue.jump(uid);
                    self.load(&mut state, true, 0.0);
                }
                _ => {
                    state.playing = false;
                    state.loaded = None;
                    state.upcoming = None;
                    state.pending_position = Some(0.0);
                }
            }
        } else {
            state.upcoming = None;
            self.sync_next(&mut state);
        }
        self.publish(state);

        if let Some(track) = track {
            if missing {
                let changed = store::set_missing(&self.db.lock(), track.id, true).unwrap_or(false);
                if changed {
                    self.notify(Notice::Missing(track.id));
                }
            }
            self.notify(Notice::Problem(format!("“{}” can’t be played: {message}.", track.title)));
        }
    }

    fn tick(&self, elapsed: f64) {
        let mut state = self.state.lock();
        if !state.playing {
            return;
        }
        state.listened += elapsed;
        if state.counted {
            return;
        }
        let Some(item) = state.queue.current().cloned() else { return };
        let conn = self.db.lock();
        let duration: f64 = conn
            .query_row("SELECT duration FROM tracks WHERE id = ?", [item.track_id], |r| r.get(0))
            .unwrap_or(0.0);
        if state.listened < PLAYED_AFTER.min(duration / 2.0) {
            return;
        }
        state.counted = true;
        drop(state);
        let now = now_ms();
        let recorded = conn
            .execute("INSERT INTO history (track_id, played_at) VALUES (?, ?)", [item.track_id, now])
            .and_then(|_| {
                conn.execute(
                    "UPDATE tracks SET play_count = play_count + 1, last_played_at = ? WHERE id = ?",
                    [now, item.track_id],
                )
            });
        drop(conn);
        match recorded {
            Ok(_) => self.notify(Notice::Played(item.track_id)),
            Err(error) => log::error!("could not record history: {error}"),
        }
    }

    // ---- Controls --------------------------------------------------------

    pub fn play_tracks(
        &self,
        tracks: &[i64],
        start: Option<usize>,
        shuffle: Option<bool>,
        context: Option<serde_json::Value>,
    ) {
        if tracks.is_empty() {
            return;
        }
        let mut state = self.state.lock();
        if let Some(shuffle) = shuffle {
            state.queue.shuffle = shuffle;
        }
        state.queue.replace(tracks, start);
        state.failed.clear();
        state.context = context;
        state.queue_version += 1;
        self.load(&mut state, true, 0.0);
        self.publish(state);
    }

    pub fn play(&self) {
        let mut state = self.state.lock();
        if state.queue.is_empty() || state.playing {
            return;
        }
        if state.loaded.is_some() {
            state.playing = true;
            self.engine.send(Command::Resume);
        } else {
            // First play after a restart, or another try after a failure.
            let position = state.pending_position.unwrap_or(0.0);
            state.failed.clear();
            self.load(&mut state, true, position);
        }
        self.publish(state);
    }

    pub fn pause(&self) {
        let mut state = self.state.lock();
        if !state.playing {
            return;
        }
        state.playing = false;
        self.engine.send(Command::Pause);
        self.publish(state);
        self.save();
    }

    pub fn toggle(&self) {
        if self.state.lock().playing {
            self.pause()
        } else {
            self.play()
        }
    }

    pub fn next(&self) {
        let mut state = self.state.lock();
        let Some(uid) = state.queue.next(false, &state.failed).map(|i| i.uid) else { return };
        let play = state.playing;
        state.queue.jump(uid);
        self.load(&mut state, play, 0.0);
        self.publish(state);
    }

    pub fn previous(&self) {
        let mut state = self.state.lock();
        let target = if self.position(&state) > RESTART_AFTER {
            None
        } else {
            state.queue.previous(&state.failed).map(|i| i.uid)
        };
        match target {
            Some(uid) => {
                let play = state.playing;
                state.queue.jump(uid);
                self.load(&mut state, play, 0.0);
                self.publish(state);
            }
            None => {
                drop(state);
                self.seek(0.0);
            }
        }
    }

    pub fn seek(&self, seconds: f64) {
        let mut state = self.state.lock();
        if state.queue.is_empty() || !seconds.is_finite() {
            return;
        }
        let seconds = seconds.max(0.0);
        if state.loaded.is_some() {
            self.engine.send(Command::Seek(seconds));
            state.unsaved = true;
            let mut snapshot = self.snapshot_of(&state);
            // The engine has not caught up yet; report where it is going.
            snapshot.position = seconds.min(snapshot.duration);
            drop(state);
            self.notify(Notice::State(Box::new(snapshot)));
        } else {
            state.pending_position = Some(seconds);
            self.publish(state);
        }
    }

    pub fn seek_by(&self, delta: f64) {
        let position = self.snapshot().position;
        self.seek(position + delta);
    }

    fn send_volume(&self, state: &State) {
        // Squaring makes the slider feel even across its range.
        let gain = if state.muted { 0.0 } else { state.volume * state.volume };
        self.engine.send(Command::SetVolume(gain as f32));
    }

    pub fn set_volume(&self, volume: f64) {
        if !volume.is_finite() {
            return;
        }
        let mut state = self.state.lock();
        state.volume = volume.clamp(0.0, 1.0);
        state.muted = false;
        self.send_volume(&state);
        self.publish(state);
    }

    pub fn change_volume(&self, delta: f64) {
        let volume = {
            let state = self.state.lock();
            if state.muted { 0.0 } else { state.volume }
        };
        // Round, so repeated steps do not drift.
        self.set_volume(((volume + delta) * 100.0).round() / 100.0);
    }

    pub fn toggle_mute(&self) {
        let mut state = self.state.lock();
        state.muted = !state.muted;
        self.send_volume(&state);
        self.publish(state);
    }

    pub fn set_shuffle(&self, shuffle: bool) {
        let mut state = self.state.lock();
        state.queue.set_shuffle(shuffle);
        state.queue_version += 1;
        self.sync_next(&mut state);
        self.publish(state);
    }

    pub fn toggle_shuffle(&self) {
        let shuffle = !self.state.lock().queue.shuffle;
        self.set_shuffle(shuffle);
    }

    pub fn set_repeat(&self, repeat: Repeat) {
        let mut state = self.state.lock();
        state.queue.repeat = repeat;
        self.sync_next(&mut state);
        self.publish(state);
    }

    pub fn cycle_repeat(&self) {
        let repeat = match self.state.lock().queue.repeat {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        };
        self.set_repeat(repeat);
    }

    pub fn current_track(&self) -> Option<i64> {
        self.state.lock().queue.current().map(|i| i.track_id)
    }

    // ---- Queue -----------------------------------------------------------

    pub fn enqueue(&self, tracks: &[i64], first: bool) {
        let mut state = self.state.lock();
        if state.queue.is_empty() {
            drop(state);
            return self.play_tracks(tracks, Some(0), None, None);
        }
        state.queue.add(tracks, first);
        state.queue_version += 1;
        self.sync_next(&mut state);
        self.publish(state);
    }

    pub fn queue_jump(&self, uid: Uid) {
        let mut state = self.state.lock();
        if state.queue.jump(uid) {
            state.failed.remove(&uid);
            self.load(&mut state, true, 0.0);
            self.publish(state);
        }
    }

    fn remove_items(&self, keep: impl Fn(&Item) -> bool) {
        let mut state = self.state.lock();
        let before = state.queue.items().len();
        let lost_current = state.queue.remove(keep);
        if state.queue.items().len() == before {
            return;
        }
        state.queue_version += 1;
        if state.queue.is_empty() {
            state.context = None;
        }
        if lost_current {
            let play = state.playing;
            self.load(&mut state, play, 0.0);
        } else {
            self.sync_next(&mut state);
        }
        self.publish(state);
    }

    pub fn queue_remove(&self, uids: &[Uid]) {
        self.remove_items(|item| !uids.contains(&item.uid));
    }

    /// Takes songs that left the library out of the queue.
    pub fn forget_tracks(&self, tracks: &[i64]) {
        self.remove_items(|item| !tracks.contains(&item.track_id));
    }

    pub fn queue_move(&self, uid: Uid, before: Option<Uid>) {
        let mut state = self.state.lock();
        state.queue.move_item(uid, before);
        state.queue_version += 1;
        self.sync_next(&mut state);
        self.publish(state);
    }

    pub fn queue_clear(&self) {
        let mut state = self.state.lock();
        state.queue.clear_upcoming();
        state.queue_version += 1;
        self.sync_next(&mut state);
        self.publish(state);
    }

    /// Path of the current song's file, for the waveform and similar.
    pub fn path_of(&self, track_id: i64) -> Result<PathBuf> {
        let path: String = self
            .db
            .lock()
            .query_row("SELECT path FROM tracks WHERE id = ?", [track_id], |r| r.get(0))?;
        Ok(PathBuf::from(path))
    }
}
