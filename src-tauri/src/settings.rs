//! User settings. Stored one row per key, so adding a setting never needs a
//! migration: missing keys simply fall back to their default.

use std::collections::BTreeMap;
use std::sync::Arc;

use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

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
    pub hidden_sidebar: Vec<String>,
    pub hidden_home: Vec<String>,
    pub compact_player: bool,
    pub start_page: String,
    pub close_to_tray: bool,
    pub minimize_to_tray: bool,
    pub autostart: bool,
    pub start_minimized: bool,
    pub notifications: bool,

    // Playback
    pub remember_volume: bool,
    pub default_volume: f64,
    pub crossfade: f64,
    pub gapless: bool,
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

pub fn default_shortcuts() -> BTreeMap<String, Shortcut> {
    [
        ("playPause", "Space"),
        ("next", "Ctrl+ArrowRight"),
        ("previous", "Ctrl+ArrowLeft"),
        ("volumeUp", "Ctrl+ArrowUp"),
        ("volumeDown", "Ctrl+ArrowDown"),
        ("mute", "Ctrl+M"),
        ("like", "Ctrl+L"),
        ("shuffle", "Ctrl+S"),
        ("repeat", "Ctrl+R"),
        ("search", "Ctrl+K"),
        ("queue", "Ctrl+Q"),
        ("miniPlayer", "Ctrl+Shift+M"),
    ]
    .into_iter()
    .map(|(action, app)| (action.to_string(), Shortcut { app: app.into(), global: String::new() }))
    .collect()
}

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

            hidden_sidebar: vec![],
            hidden_home: vec![],
            compact_player: false,
            start_page: "home".into(),
            close_to_tray: false,
            minimize_to_tray: false,
            autostart: false,
            start_minimized: true,
            notifications: false,

            remember_volume: true,
            default_volume: 0.7,
            crossfade: 0.0,
            gapless: true,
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
        self.zoom = self.zoom.clamp(0.8, 1.5);
        self.artwork_size = self.artwork_size.clamp(300, 2000);
        if !is_colour(&self.accent) {
            self.accent = Self::default().accent;
        }
        self.dark_colours.retain(|_, colour| is_colour(colour));
        self.light_colours.retain(|_, colour| is_colour(colour));
        // Make sure actions added in newer versions exist.
        for (action, shortcut) in default_shortcuts() {
            self.shortcuts.entry(action).or_insert(shortcut);
        }
        self
    }
}

pub struct SettingsStore {
    db: Arc<Db>,
    current: RwLock<Settings>,
}

impl SettingsStore {
    pub fn load(db: Arc<Db>, default_library: String) -> Result<Self> {
        let mut stored = Map::new();
        {
            let conn = db.lock();
            let mut stmt = conn.prepare("SELECT key, value FROM settings")?;
            let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
            for row in rows {
                let (key, value) = row?;
                if let Ok(value) = serde_json::from_str(&value) {
                    stored.insert(key, value);
                }
            }
        }
        let mut settings = merge(&Settings::default(), stored);
        if settings.library_path.is_empty() {
            settings.library_path = default_library;
        }
        Ok(Self { db, current: RwLock::new(settings.sanitise()) })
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
