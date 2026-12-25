//! User settings. Stored one row per key, so adding a setting never needs a
//! migration: missing keys simply fall back to their default.

use std::collections::BTreeMap;
use std::sync::Arc;

use parking_lot::RwLock;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::audio::equaliser::{BANDS, RANGE};
use crate::db::Db;
use crate::error::{Error, Result};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum ImportMode {
    Ask,
    Copy,
    Reference,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum AutoScan {
    Off,
    Startup,
    Periodic,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum DuplicateMode {
    /// Keep everything.
    Off,
    /// Skip files with identical content.
    Exact,
    /// Also skip songs with the same title, artist and length.
    Similar,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum WriteTags {
    Never,
    /// Only files Audify copied into its own library.
    Managed,
    /// Also the user's original files.
    All,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Shortcut {
    /// Works while the app has focus, e.g. "Ctrl+Right". Empty means unassigned.
    pub app: String,
    /// Works from anywhere in Windows. Empty means unassigned.
    pub global: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    // Appearance
    pub theme: String,
    pub accent: String,
    /// Colours the user changed, by the part of the interface they belong to.
    pub dark_colours: BTreeMap<String, String>,
    pub light_colours: BTreeMap<String, String>,
    pub density: String,
    pub seekbar: String,
    pub artwork_colors: bool,
    pub zoom: f64,
    pub animations: bool,

    // Interface
    pub sidebar_open: bool,
    /// The tabs from top to bottom. Empty means the usual order.
    pub sidebar_order: Vec<String>,
    pub hidden_sidebar: Vec<String>,
    pub hidden_home: Vec<String>,
    /// "sidebar", "content" and "queue" from left to right.
    pub panel_order: Vec<String>,
    /// What the players of the services are below: one of the panels.
    pub player_place: String,
    /// Sizes the user dragged them to, in pixels. 0 means the usual size.
    pub sidebar_width: f64,
    pub queue_width: f64,
    pub player_height: f64,
    /// The music service picked in each place, such as "library" to "spotify".
    pub service_tabs: BTreeMap<String, String>,
    pub compact_player: bool,
    pub start_page: String,
    /// The last year whose look back was opened by itself.
    pub wrapped_seen: i32,
    pub close_to_tray: bool,
    pub minimize_to_tray: bool,
    pub autostart: bool,
    pub start_minimized: bool,
    pub notifications: bool,

    // Privacy
    /// Pictures from Spotify, SoundCloud and YouTube: "ask", "on" or "off".
    pub online_covers: String,
    /// Shows the current song in the user's Discord profile.
    pub discord: bool,
    /// Stays above games there, see `integrations::discord`.
    pub discord_first: bool,
    /// The Discord application that does it, if not the built-in one.
    pub discord_app: String,

    // Playback
    pub remember_volume: bool,
    pub default_volume: f64,
    pub crossfade: f64,
    pub gapless: bool,
    pub equaliser: bool,
    /// In decibels, from the lowest band to the highest.
    pub equaliser_bands: [f64; BANDS],
    pub default_shuffle: String,
    pub default_repeat: String,
    pub output_device: Option<String>,
    pub remember_position: bool,
    pub resume_on_launch: bool,
    pub auto_continue: bool,

    // Library
    pub library_path: String,
    pub import_mode: ImportMode,
    pub auto_scan: AutoScan,
    pub duplicates: DuplicateMode,
    pub infer_from_filename: bool,
    pub write_tags: WriteTags,
    pub folder_artwork: bool,
    pub artwork_size: u32,

    // Keyboard
    pub shortcuts: BTreeMap<String, Shortcut>,
}

/// Inside Audify, the same keys as in Spotify. Everywhere else they need three
/// more, so that they are never pressed by accident while typing or in a game.
/// Ctrl+Alt alone is taken by too many programs, and types letters on some keyboards.
pub fn default_shortcuts() -> BTreeMap<String, Shortcut> {
    [
        ("playPause", "Space", "Ctrl+Alt+Shift+Space"),
        ("next", "Ctrl+ArrowRight", "Ctrl+Alt+Shift+ArrowRight"),
        ("previous", "Ctrl+ArrowLeft", "Ctrl+Alt+Shift+ArrowLeft"),
        ("seekForward", "Shift+ArrowRight", ""),
        ("seekBack", "Shift+ArrowLeft", ""),
        ("volumeUp", "Ctrl+ArrowUp", "Ctrl+Alt+Shift+ArrowUp"),
        ("volumeDown", "Ctrl+ArrowDown", "Ctrl+Alt+Shift+ArrowDown"),
        ("mute", "M", "Ctrl+Alt+Shift+M"),
        ("like", "Alt+Shift+B", "Ctrl+Alt+Shift+B"),
        ("shuffle", "Ctrl+S", ""),
        ("repeat", "Ctrl+R", ""),
        ("search", "Ctrl+K", ""),
        ("filter", "Ctrl+F", ""),
        ("home", "Alt+Shift+H", ""),
        ("library", "Alt+Shift+0", ""),
        ("playlists", "Alt+Shift+1", ""),
        ("artists", "Alt+Shift+3", ""),
        ("albums", "Alt+Shift+4", ""),
        ("liked", "Alt+Shift+S", ""),
        ("nowPlaying", "Alt+Shift+J", ""),
        ("queue", "Alt+Shift+Q", ""),
        ("sidebar", "Alt+Shift+L", ""),
        ("miniPlayer", "Alt+Shift+M", ""),
        ("settings", "Ctrl+Comma", ""),
        ("shortcuts", "Ctrl+Slash", ""),
    ]
    .into_iter()
    .map(|(action, app, global)| {
        (action.to_string(), Shortcut { app: app.into(), global: global.into() })
    })
    .collect()
}

const PANELS: [&str; 3] = ["sidebar", "content", "queue"];

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "dark".into(),
            accent: "#5cc3ee".into(),
            dark_colours: BTreeMap::new(),
            light_colours: BTreeMap::new(),
            density: "comfortable".into(),
            seekbar: "waveform".into(),
            artwork_colors: true,
            zoom: 1.0,
            animations: true,

            sidebar_open: true,
            sidebar_order: vec![],
            hidden_sidebar: vec![],
            hidden_home: vec![],
            panel_order: PANELS.map(String::from).to_vec(),
            player_place: "sidebar".into(),
            sidebar_width: 0.0,
            queue_width: 0.0,
            player_height: 0.0,
            service_tabs: BTreeMap::new(),
            compact_player: false,
            start_page: "home".into(),
            wrapped_seen: 0,
            close_to_tray: false,
            minimize_to_tray: false,
            autostart: false,
            start_minimized: true,
            notifications: false,

            online_covers: "ask".into(),
            discord: false,
            discord_first: false,
            discord_app: String::new(),

            remember_volume: true,
            default_volume: 0.4,
            crossfade: 0.0,
            gapless: true,
            equaliser: false,
            equaliser_bands: [0.0; BANDS],
            default_shuffle: "remember".into(),
            default_repeat: "remember".into(),
            output_device: None,
            remember_position: true,
            resume_on_launch: false,
            auto_continue: true,

            library_path: String::new(),
            import_mode: ImportMode::Ask,
            auto_scan: AutoScan::Startup,
            duplicates: DuplicateMode::Exact,
            infer_from_filename: true,
            write_tags: WriteTags::Managed,
            folder_artwork: true,
            artwork_size: 800,

            shortcuts: default_shortcuts(),
        }
    }
}

/// "#rrggbb"
fn is_colour(text: &str) -> bool {
    text.len() == 7 && text.starts_with('#') && text[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

impl Settings {
    /// Clamps values a hand-edited database or an old version could get wrong.
    fn sanitise(mut self) -> Self {
        self.default_volume = self.default_volume.clamp(0.0, 1.0);
        self.crossfade = self.crossfade.clamp(0.0, 12.0);
        let range = f64::from(RANGE);
        self.equaliser_bands = self.equaliser_bands.map(|gain| gain.clamp(-range, range));
        self.zoom = self.zoom.clamp(0.8, 1.5);
        self.artwork_size = self.artwork_size.clamp(300, 2000);
        if !is_colour(&self.accent) {
            self.accent = Self::default().accent;
        }
        self.dark_colours.retain(|_, colour| is_colour(colour));
        self.light_colours.retain(|_, colour| is_colour(colour));
        let mut panels = self.panel_order.clone();
        panels.sort();
        let mut known = PANELS;
        known.sort();
        if panels != known {
            self.panel_order = Self::default().panel_order;
        }
        if !PANELS.contains(&self.player_place.as_str()) {
            self.player_place = Self::default().player_place;
        }
        for size in [&mut self.sidebar_width, &mut self.queue_width, &mut self.player_height] {
            *size = size.clamp(0.0, 2000.0);
        }
        // Make sure actions added in newer versions exist.
        for (action, mut shortcut) in default_shortcuts() {
            if self.shortcuts.contains_key(&action) {
                continue;
            }
            // What the user chose for something else stays with that.
            for own in self.shortcuts.values() {
                if own.app == shortcut.app {
                    shortcut.app.clear();
                }
                if own.global == shortcut.global {
                    shortcut.global.clear();
                }
            }
            self.shortcuts.insert(action, shortcut);
        }
        self
    }
}

pub struct SettingsStore {
    db: Arc<Db>,
    current: RwLock<Settings>,
}

/// The settings in a database, with the defaults for everything else.
pub fn read(conn: &Connection) -> Result<Settings> {
    let mut stored = Map::new();
    let mut stmt = conn.prepare("SELECT key, value FROM settings")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    for row in rows {
        let (key, value) = row?;
        if let Ok(value) = serde_json::from_str(&value) {
            stored.insert(key, value);
        }
    }
    Ok(merge(&Settings::default(), stored).sanitise())
}

impl SettingsStore {
    pub fn load(db: Arc<Db>, default_library: String) -> Result<Self> {
        let mut settings = read(&db.lock())?;
        if settings.library_path.is_empty() {
            settings.library_path = default_library;
        }
        Ok(Self { db, current: RwLock::new(settings) })
    }

    pub fn get(&self) -> Settings {
        self.current.read().clone()
    }

    /// Applies a partial update and returns (previous, updated).
    pub fn update(&self, patch: Map<String, Value>) -> Result<(Settings, Settings)> {
        let mut current = self.current.write();
        let previous = current.clone();

        let mut merged = to_map(&previous)?;
        for (key, value) in &patch {
            if !merged.contains_key(key) {
                return Err(Error::msg(format!("Unknown setting: {key}")));
            }
            merged.insert(key.clone(), value.clone());
        }
        let updated: Settings = serde_json::from_value::<Settings>(Value::Object(merged))
            .map_err(|e| Error::msg(format!("Invalid setting: {e}")))?
            .sanitise();

        let updated_map = to_map(&updated)?;
        let mut conn = self.db.lock();
        let tx = conn.transaction()?;
        for key in patch.keys() {
            tx.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                [key, &updated_map[key].to_string()],
            )?;
        }
        tx.commit()?;
        *current = updated.clone();
        Ok((previous, updated))
    }
}

fn to_map(settings: &Settings) -> Result<Map<String, Value>> {
    match serde_json::to_value(settings)? {
        Value::Object(map) => Ok(map),
        _ => unreachable!("settings always serialise to an object"),
    }
}

/// Applies stored values one at a time so one bad value cannot reset the rest.
fn merge(base: &Settings, stored: Map<String, Value>) -> Settings {
    let mut good = to_map(base).unwrap_or_default();
    for (key, value) in stored {
        if !good.contains_key(&key) {
            continue;
        }
        let mut candidate = good.clone();
        candidate.insert(key.clone(), value);
        if serde_json::from_value::<Settings>(Value::Object(candidate.clone())).is_ok() {
            good = candidate;
        } else {
            log::warn!("ignoring invalid stored setting {key}");
        }
    }
    serde_json::from_value(Value::Object(good)).unwrap_or_else(|_| base.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn patch(value: Value) -> Map<String, Value> {
        value.as_object().unwrap().clone()
    }

    #[test]
    fn new_shortcuts_leave_the_users_own_alone() {
        let mut settings = Settings::default();
        // As if saved before the filter had a shortcut, with its keys for shuffle.
        settings.shortcuts.remove("filter");
        settings.shortcuts.get_mut("shuffle").unwrap().app = "Ctrl+F".into();
        let settings = settings.sanitise();
        assert_eq!(settings.shortcuts["shuffle"].app, "Ctrl+F");
        assert_eq!(settings.shortcuts["filter"].app, "");

        let mut combos: Vec<String> = default_shortcuts()
            .into_values()
            .flat_map(|s| [s.app, s.global])
            .filter(|combo| !combo.is_empty())
            .collect();
        let all = combos.len();
        combos.sort();
        combos.dedup();
        assert_eq!(combos.len(), all, "two actions share a shortcut");
    }

    #[test]
    fn panels_are_always_complete() {
        let settings = Settings {
            panel_order: vec!["queue".into(), "queue".into(), "content".into()],
            player_place: "nowhere".into(),
            sidebar_width: -5.0,
            ..Settings::default()
        }
        .sanitise();
        assert_eq!(settings.panel_order, PANELS);
        assert_eq!((settings.player_place.as_str(), settings.sidebar_width), ("sidebar", 0.0));
    }

    #[test]
    fn updates_persist_and_bad_values_are_isolated() {
        let db = Arc::new(Db::in_memory());
        let store = SettingsStore::load(db.clone(), "C:/Music".into()).unwrap();
        store.update(patch(json!({ "crossfade": 40.0, "theme": "light",
                "darkColours": { "panel": "#102030", "text": "url(x)" } }))).unwrap();
        assert!(store.update(patch(json!({ "nope": 1 }))).is_err());
        db.lock()
            .execute("INSERT INTO settings (key, value) VALUES ('gapless', '\"broken\"')", [])
            .unwrap();

        let reloaded = SettingsStore::load(db, "C:/Music".into()).unwrap().get();
        assert_eq!(reloaded.theme, "light");
        assert_eq!(reloaded.dark_colours, BTreeMap::from([("panel".into(), "#102030".into())]));
        assert_eq!(reloaded.crossfade, 12.0);
        assert!(reloaded.gapless);
        assert_eq!(reloaded.library_path, "C:/Music");
    }
}
