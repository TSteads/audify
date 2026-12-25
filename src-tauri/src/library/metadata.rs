//! Reading and writing audio file tags.

use std::fs;
use std::path::{Path, PathBuf};

use lofty::config::{ParseOptions, WriteOptions};
use lofty::file::{AudioFile, FileType, TaggedFile, TaggedFileExt};
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::probe::Probe;
use lofty::tag::{Accessor, ItemKey, Tag};

use crate::error::{Error, Result};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Metadata {
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub genre: Option<String>,
    pub year: Option<i64>,
    pub track_no: Option<i64>,
    pub disc_no: Option<i64>,
    pub duration: f64,
    pub format: String,
    pub bitrate: Option<i64>,
    pub sample_rate: Option<i64>,
    pub channels: Option<i64>,
}

pub struct FileDetails {
    pub meta: Metadata,
    pub artwork: Option<Vec<u8>>,
}

fn open(path: &Path, options: ParseOptions) -> std::result::Result<TaggedFile, String> {
    Probe::open(path)
        .map_err(|e| e.to_string())?
        .options(options)
        .guess_file_type()
        .map_err(|e| e.to_string())?
        .read()
        .map_err(|e| e.to_string())
}

/// Reads tags, audio properties and artwork. A file with damaged tags is still
/// accepted as long as its audio can be decoded.
pub fn read(path: &Path, infer: bool, folder_artwork: bool) -> Result<FileDetails> {
    let file = open(path, ParseOptions::new()).or_else(|_| {
        let mut options = ParseOptions::new();
        options.read_tags(false);
        open(path, options)
    });

    let mut meta = Metadata::default();
    let mut artwork = None;

    match &file {
        Ok(file) => {
            let props = file.properties();
            meta.duration = props.duration().as_secs_f64();
            meta.bitrate = props.audio_bitrate().or(props.overall_bitrate()).map(i64::from);
            meta.sample_rate = props.sample_rate().map(i64::from);
            meta.channels = props.channels().map(i64::from);
            meta.format = format_name(file.file_type(), path);

            // The primary tag wins; other tags (e.g. ID3v1) only fill gaps.
            let primary = file.primary_tag();
            let others = file.tags().iter().filter(|t| Some(t.tag_type()) != primary.map(|p| p.tag_type()));
            for tag in primary.into_iter().chain(others) {
                fill_from_tag(&mut meta, tag);
                if artwork.is_none() {
                    artwork = tag
                        .get_picture_type(PictureType::CoverFront)
                        .or_else(|| tag.pictures().first())
                        .map(|p| p.data().to_vec());
                }
            }
        }
        Err(_) => meta.format = extension(path).to_uppercase(),
    }

    // Some files carry no usable length. Ask the decoder, which also confirms
    // that the file really is playable audio.
    if meta.duration <= 0.0 {
        let info = crate::audio::decoder::inspect(path)
            .map_err(|e| Error::msg(format!("Not a playable audio file ({e})")))?;
        meta.duration = info.duration.unwrap_or(0.0);
        meta.sample_rate = meta.sample_rate.or(Some(info.sample_rate as i64));
        meta.channels = meta.channels.or(Some(info.channels as i64));
    }

    if meta.title.is_empty() {
        apply_filename(&mut meta, path, infer);
    }
    if artwork.is_none() && folder_artwork {
        artwork = find_folder_artwork(path).and_then(|p| fs::read(p).ok());
    }
    Ok(FileDetails { meta, artwork })
}

fn clean(value: Option<impl AsRef<str>>) -> Option<String> {
    value
        .map(|v| v.as_ref().replace('\0', "").trim().to_string())
        .filter(|v| !v.is_empty())
}

fn fill_from_tag(meta: &mut Metadata, tag: &Tag) {
    if meta.title.is_empty() {
        meta.title = clean(tag.title()).unwrap_or_default();
    }
    meta.artist = meta.artist.take().or_else(|| clean(tag.artist()));
    meta.album = meta.album.take().or_else(|| clean(tag.album()));
    meta.album_artist = meta.album_artist.take().or_else(|| clean(tag.get_string(ItemKey::AlbumArtist)));
    meta.genre = meta.genre.take().or_else(|| clean(tag.genre()));
    meta.track_no = meta.track_no.or(tag.track().map(i64::from)).filter(|n| *n > 0);
    meta.disc_no = meta.disc_no.or(tag.disk().map(i64::from)).filter(|n| *n > 0);
    meta.year = meta.year.or_else(|| {
        tag.get_string(ItemKey::RecordingDate)
            .or_else(|| tag.get_string(ItemKey::Year))
            .and_then(parse_year)
    });
}

fn parse_year(text: &str) -> Option<i64> {
    let digits: String = text.trim().chars().take_while(char::is_ascii_digit).take(4).collect();
    digits.parse().ok().filter(|y| (1000..=2999).contains(y))
}

fn extension(path: &Path) -> String {
    path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase()
}

fn format_name(file_type: FileType, path: &Path) -> String {
    match file_type {
        FileType::Mpeg => "MP3".into(),
        FileType::Flac => "FLAC".into(),
        FileType::Mp4 => "M4A".into(),
        FileType::Wav => "WAV".into(),
        FileType::Aiff => "AIFF".into(),
        FileType::Vorbis => "OGG".into(),
        FileType::Aac => "AAC".into(),
        _ => extension(path).to_uppercase(),
    }
}

/// Derives a title from the file name. With `infer`, understands the common
/// "01 - Artist - Title" and "Artist - Title" patterns.
fn apply_filename(meta: &mut Metadata, path: &Path, infer: bool) {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Untitled");
    let mut name = stem.replace('_', " ");
    if infer {
        let trimmed = name.trim_start();
        let digits = trimmed.chars().take_while(char::is_ascii_digit).count();
        if (1..=3).contains(&digits) {
            let rest = &trimmed[digits..];
            let without = rest.trim_start_matches(['.', '-', ')', ' ']);
            // "99 Problems" is a title; "01. Problems" and "01 - Problems" are numbered.
            let separated = rest.starts_with(['.', '-', ')']) || rest.starts_with(" -");
            if (separated || trimmed.starts_with('0')) && !without.is_empty() {
                meta.track_no = meta.track_no.or(trimmed[..digits].parse().ok()).filter(|n| *n > 0);
                name = without.to_string();
            }
        }
        if let Some((artist, title)) = name.clone().split_once(" - ") {
            if !artist.trim().is_empty() && !title.trim().is_empty() {
                if meta.artist.is_none() {
                    meta.artist = Some(artist.trim().to_string());
                }
                name = title.to_string();
            }
        }
    }
    let name = name.trim();
    meta.title = if name.is_empty() { stem.to_string() } else { name.to_string() };
}

fn find_folder_artwork(path: &Path) -> Option<PathBuf> {
    let dir = path.parent()?;
    for name in ["cover", "folder", "front", "album"] {
        for ext in ["jpg", "jpeg", "png", "webp"] {
            let candidate = dir.join(format!("{name}.{ext}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

pub enum ArtworkChange {
    Keep,
    Remove,
    Set(Vec<u8>),
}

/// Writes tags to an audio file. The change is made on a copy that then
/// replaces the original in one step, so an interrupted write cannot damage
/// the song, and a file that is currently playing is not disturbed.
pub fn write(path: &Path, meta: &Metadata, artwork: ArtworkChange) -> Result<()> {
    let dir = path.parent().ok_or_else(|| Error::msg("The file has no parent folder"))?;
    let ext = extension(path);
    let temp = dir.join(format!(".audify-{}.{ext}", rand::random::<u32>()));
    let result = write_copy(path, &temp, meta, artwork)
        .and_then(|()| fs::rename(&temp, path).map_err(Error::from));
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

fn write_copy(path: &Path, temp: &Path, meta: &Metadata, artwork: ArtworkChange) -> Result<()> {
    fs::copy(path, temp)?;
    let mut file = open(path, ParseOptions::new())
        .map_err(|e| Error::msg(format!("Could not read the existing tags: {e}")))?;
    let tag_type = file.primary_tag_type();
    if file.tag(tag_type).is_none() {
        file.insert_tag(Tag::new(tag_type));
    }
    let tag = file.tag_mut(tag_type).ok_or_else(|| Error::msg("This format cannot store tags"))?;

    tag.set_title(meta.title.clone());
    set_text(tag, ItemKey::TrackArtist, &meta.artist);
    set_text(tag, ItemKey::AlbumTitle, &meta.album);
    set_text(tag, ItemKey::AlbumArtist, &meta.album_artist);
    set_text(tag, ItemKey::Genre, &meta.genre);
    tag.remove_key(ItemKey::Year);
    set_text(tag, ItemKey::RecordingDate, &meta.year.map(|y| y.to_string()));
    match meta.track_no {
        Some(n) => tag.set_track(n as u32),
        None => tag.remove_track(),
    }
    match meta.disc_no {
        Some(n) => tag.set_disk(n as u32),
        None => tag.remove_disk(),
    }
    match artwork {
        ArtworkChange::Keep => {}
        ArtworkChange::Remove => {
            while tag.picture_count() > 0 {
                tag.remove_picture(0);
            }
        }
        ArtworkChange::Set(data) => {
            while tag.picture_count() > 0 {
                tag.remove_picture(0);
            }
            let mime = if data.starts_with(&[0x89, b'P', b'N', b'G']) {
                MimeType::Png
            } else {
                MimeType::Jpeg
            };
            tag.push_picture(
                Picture::unchecked(data).pic_type(PictureType::CoverFront).mime_type(mime).build(),
            );
        }
    }

    file.save_to_path(temp, WriteOptions::default())
        .map_err(|e| Error::msg(format!("Could not write tags: {e}")))
}

fn set_text(tag: &mut Tag, key: ItemKey, value: &Option<String>) {
    match value.as_deref().filter(|v| !v.is_empty()) {
        Some(value) => {
            tag.insert_text(key, value.to_string());
        }
        None => tag.remove_key(key),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(file: &str, infer: bool) -> (String, Option<String>, Option<i64>) {
        let mut meta = Metadata::default();
        apply_filename(&mut meta, Path::new(file), infer);
        (meta.title, meta.artist, meta.track_no)
    }

    #[test]
    fn filename_patterns() {
        assert_eq!(named("Daft Punk - One More Time.mp3", true), ("One More Time".into(), Some("Daft Punk".into()), None));
        assert_eq!(named("03 - Moby - Porcelain.mp3", true), ("Porcelain".into(), Some("Moby".into()), Some(3)));
        assert_eq!(named("07. Intro.mp3", true), ("Intro".into(), None, Some(7)));
        assert_eq!(named("99 Problems.mp3", true), ("99 Problems".into(), None, None));
        assert_eq!(named("1979.mp3", true), ("1979".into(), None, None));
        assert_eq!(named("505.mp3", true), ("505".into(), None, None));
        assert_eq!(named("A - B.mp3", false), ("A - B".into(), None, None));
    }

    #[test]
    fn years() {
        assert_eq!(parse_year("1997-05-21"), Some(1997));
        assert_eq!(parse_year("n/a"), None);
        assert_eq!(parse_year("97"), None);
    }
}
