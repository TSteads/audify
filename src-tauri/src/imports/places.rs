//! Where music usually is on a PC. These are only suggestions: nothing is
//! searched before the user has picked a place and started the search.

use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, Manager};
use walkdir::DirEntry;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub path: String,
    pub name: String,
    /// "folder", "app" for music folders of other programs, or "drive".
    pub kind: &'static str,
}

/// Folders inside Music where other programs keep the user's own files.
const APP_FOLDERS: [(&str, &str); 6] = [
    ("iTunes/iTunes Media/Music", "iTunes"),
    ("Apple Music/Media/Music", "Apple Music"),
    ("Amazon Music", "Amazon Music"),
    ("MusicBee", "MusicBee"),
    ("MediaMonkey", "MediaMonkey"),
    ("Bandcamp", "Bandcamp"),
];

pub fn suggestions(app: &AppHandle) -> Vec<Place> {
    let paths = app.path();
    let mut places = Vec::new();
    let mut add = |path: PathBuf, name: &str, kind| {
        if path.is_dir() {
            places.push(Place { path: path.to_string_lossy().into(), name: name.into(), kind });
        }
    };
    if let Ok(music) = paths.audio_dir() {
        add(music.clone(), "Music", "folder");
        for (folder, name) in APP_FOLDERS {
            add(music.join(folder), name, "app");
        }
    }
    for (path, name) in [
        (paths.download_dir(), "Downloads"),
        (paths.desktop_dir(), "Desktop"),
        (paths.document_dir(), "Documents"),
        (paths.video_dir(), "Videos"),
    ] {
        if let Ok(path) = path {
            add(path, name, "folder");
        }
    }
    for letter in 'C'..='Z' {
        add(PathBuf::from(format!("{letter}:\\")), &format!("Drive {letter}:"), "drive");
    }
    places
}

/// Whether a search may go into this folder. System folders, program files and
/// the private data of other programs are always left out.
pub fn may_enter(entry: &DirEntry) -> bool {
    if entry.depth() == 0 || !entry.file_type().is_dir() {
        return true;
    }
    let name = entry.file_name().to_string_lossy().to_lowercase();
    if name.starts_with('.') || name.starts_with('$') {
        return false;
    }
    const PRIVATE: [&str; 9] = [
        "appdata", "application data", "programdata", "program files", "program files (x86)",
        "windows", "windowsapps", "node_modules", "system volume information",
    ];
    !PRIVATE.contains(&name.as_str()) && !is_hidden_or_system(entry.path())
}

/// Also applies when the user picks such a folder directly.
pub fn is_private(path: &Path) -> bool {
    path.components().any(|part| {
        let part = part.as_os_str().to_string_lossy().to_lowercase();
        part == "appdata" || part == "programdata" || part == "windowsapps"
    })
}

#[cfg(windows)]
fn is_hidden_or_system(path: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    const HIDDEN: u32 = 0x2;
    const SYSTEM: u32 = 0x4;
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_attributes() & (HIDDEN | SYSTEM) != 0)
}

#[cfg(not(windows))]
fn is_hidden_or_system(_: &Path) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use walkdir::WalkDir;

    #[test]
    fn private_folders_are_skipped() {
        let dir = tempfile::tempdir().unwrap();
        for folder in ["Music", "AppData/Local/Spotify", ".cache", "Program Files/Game"] {
            std::fs::create_dir_all(dir.path().join(folder)).unwrap();
        }
        let names: Vec<_> = WalkDir::new(dir.path())
            .min_depth(1)
            .into_iter()
            .filter_entry(may_enter)
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["Music"]);
        assert!(is_private(Path::new(r"C:\Users\Me\AppData\Local\Spotify\Storage")));
        assert!(!is_private(Path::new(r"C:\Users\Me\Music")));
    }
}
