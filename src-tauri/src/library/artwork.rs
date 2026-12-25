//! Album artwork cache. Images are stored once per unique picture, resized, as
//! `<id>.jpg` (large) and `<id>_s.jpg` (list thumbnails).

use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use image::imageops::FilterType;
use image::{DynamicImage, ImageReader, Limits, RgbImage};
use rusqlite::OptionalExtension;

use crate::db::{now_ms, Db};
use crate::error::{Error, Result};

const THUMBNAIL_SIZE: u32 = 176;

#[derive(Clone)]
pub struct ArtworkStore {
    dir: PathBuf,
}

impl ArtworkStore {
    pub fn new(dir: PathBuf) -> Result<Self> {
        fs::create_dir_all(&dir)?;
        Ok(Self { dir })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.jpg"))
    }

    fn thumbnail_path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}_s.jpg"))
    }

    /// Stores a picture and returns its id. Storing the same picture twice is
    /// cheap and returns the same id.
    pub fn store(&self, db: &Db, data: &[u8], max_size: u32) -> Result<String> {
        let id = blake3::hash(data).to_hex()[..32].to_string();
        let known: Option<String> = db
            .lock()
            .query_row("SELECT id FROM artworks WHERE id = ?", [&id], |r| r.get(0))
            .optional()?;
        if known.is_some() && self.path(&id).is_file() && self.thumbnail_path(&id).is_file() {
            return Ok(id);
        }

        let mut reader = ImageReader::new(Cursor::new(data)).with_guessed_format()?;
        let mut limits = Limits::default();
        limits.max_image_width = Some(12_000);
        limits.max_image_height = Some(12_000);
        reader.limits(limits);
        let image = reader.decode()?;

        let large = if image.width().max(image.height()) > max_size {
            image.resize(max_size, max_size, FilterType::Triangle)
        } else {
            image
        }
        .into_rgb8();
        let small = DynamicImage::ImageRgb8(large.clone())
            .resize_to_fill(THUMBNAIL_SIZE, THUMBNAIL_SIZE, FilterType::Triangle)
            .into_rgb8();
        let color = dominant_color(&small);

        write_jpeg(&self.path(&id), &large, 88)?;
        write_jpeg(&self.thumbnail_path(&id), &small, 84)?;
        db.lock().execute(
            "INSERT OR IGNORE INTO artworks (id, color, created_at) VALUES (?, ?, ?)",
            rusqlite::params![id, color, now_ms()],
        )?;
        Ok(id)
    }

    pub fn store_file(&self, db: &Db, path: &Path, max_size: u32) -> Result<String> {
        self.store(db, &read_image_file(path)?, max_size)
    }

    pub fn delete(&self, ids: &[String]) {
        for id in ids {
            let _ = fs::remove_file(self.path(id));
            let _ = fs::remove_file(self.thumbnail_path(id));
        }
    }
}

pub fn read_image_file(path: &Path) -> Result<Vec<u8>> {
    if fs::metadata(path)?.len() > 40 * 1024 * 1024 {
        return Err(Error::msg("That image is too large (the limit is 40 MB)"));
    }
    Ok(fs::read(path)?)
}

/// Writes through a temporary file, as import workers may store the same
/// picture at the same time.
fn write_jpeg(path: &Path, image: &RgbImage, quality: u8) -> Result<()> {
    let mut bytes = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, quality).encode_image(image)?;
    let temp = path.with_extension(format!("{}.tmp", rand::random::<u32>()));
    fs::write(&temp, bytes)?;
    if let Err(error) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        if !path.is_file() {
            return Err(error.into());
        }
    }
    Ok(())
}

/// The most characteristic colour: hues are bucketed, weighted by how
/// saturated and well-exposed each pixel is, and the winning bucket averaged.
fn dominant_color(image: &RgbImage) -> String {
    let mut buckets = [[0f64; 4]; 12];
    let mut grey = [0f64; 4];
    for pixel in image.pixels().step_by(3) {
        let [r, g, b] = pixel.0.map(|c| f64::from(c) / 255.0);
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let chroma = max - min;
        for (sum, c) in grey.iter_mut().zip([r, g, b, 1.0]) {
            *sum += c;
        }
        if chroma < 0.08 || max < 0.12 {
            continue;
        }
        let hue = if max == r {
            ((g - b) / chroma).rem_euclid(6.0)
        } else if max == g {
            (b - r) / chroma + 2.0
        } else {
            (r - g) / chroma + 4.0
        };
        let weight = chroma * chroma * max;
        let bucket = &mut buckets[(hue * 2.0) as usize % 12];
        for (sum, c) in bucket.iter_mut().zip([r, g, b, 1.0]) {
            *sum += c * weight;
        }
    }
    let best = buckets.iter().max_by(|a, b| a[3].total_cmp(&b[3])).copied().unwrap_or(grey);
    // Nearly colourless covers fall back to their average grey.
    let [r, g, b, w] = if best[3] > grey[3] * 0.004 { best } else { grey };
    let byte = |c: f64| (c / w.max(1e-9) * 255.0).round().clamp(0.0, 255.0) as u8;
    format!("#{:02x}{:02x}{:02x}", byte(r), byte(g), byte(b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    #[test]
    fn colour_prefers_saturated_pixels() {
        let mut image = RgbImage::from_pixel(60, 60, Rgb([18, 18, 18]));
        for x in 0..20 {
            for y in 0..60 {
                image.put_pixel(x, y, Rgb([200, 40, 40]));
            }
        }
        assert_eq!(dominant_color(&image), "#c82828");
        let grey = RgbImage::from_pixel(10, 10, Rgb([90, 90, 90]));
        assert_eq!(dominant_color(&grey), "#5a5a5a");
    }

    #[test]
    fn stores_once() {
        let dir = tempfile::tempdir().unwrap();
        let store = ArtworkStore::new(dir.path().join("art")).unwrap();
        let db = Db::in_memory();
        let mut png = Vec::new();
        DynamicImage::ImageRgb8(RgbImage::from_pixel(1500, 900, Rgb([10, 120, 200])))
            .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let id = store.store(&db, &png, 800).unwrap();
        assert_eq!(store.store(&db, &png, 800).unwrap(), id);
        let saved = image::open(store.path(&id)).unwrap();
        assert_eq!((saved.width(), saved.height()), (800, 480));
        assert!(store.store(&db, b"not an image", 800).is_err());
    }
}
