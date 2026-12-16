use std::path::{Path, PathBuf};

use anyhow::Result;
use image::{RgbImage, RgbaImage};

use crate::config::{Config, Format};
use crate::files;
use crate::i18n::Strings;
use crate::shot::Kind;

pub const CLIP_PREFIX: &str = "screepy-clip-";

pub struct Stored {
    pub path: PathBuf,
    pub png: Vec<u8>,
    pub dims: String,
}

pub fn dims(width: u32, height: u32) -> String {
    format!("{width} × {height}")
}

pub fn clear_clips(dir: &Path, keep: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut removed = 0;
    for e in entries.flatten() {
        let p = e.path();
        if e.file_name().to_string_lossy().starts_with(CLIP_PREFIX)
            && p != keep
            && std::fs::remove_file(p).is_ok()
        {
            removed += 1;
        }
    }
    removed
}

pub fn store_photo_in(
    img: &RgbaImage,
    copy_only: bool,
    config: &Config,
    pictures: &Path,
    scratch: &Path,
) -> Result<Stored> {
    let rgb = files::opaque(img);
    let encoded = if copy_only {
        files::Encoded {
            format: Format::Png,
            bytes: files::encode(&rgb, Format::Png, 100)?,
        }
    } else {
        files::encode_shot(&rgb, &config.screenshot)?
    };
    let path = if copy_only {
        let stem = format!("{CLIP_PREFIX}{}", files::stamp());
        files::reserve(scratch, &stem, "png")?
    } else {
        files::reserve(
            pictures,
            &files::name(config, Kind::Photo),
            encoded.format.ext(),
        )?
    };
    files::write_atomic(&path, &encoded.bytes).inspect_err(|_| {
        let _ = std::fs::remove_file(&path);
    })?;
    let png = encoded.png(&rgb)?;
    if copy_only {
        clear_clips(scratch, &path);
    }
    Ok(Stored {
        path,
        png,
        dims: dims(img.width(), img.height()),
    })
}

/// Saves a stitched scrolling capture next to the screenshots.
pub fn store_scroll_in(sheet: &RgbImage, config: &Config, pictures: &Path) -> Result<Stored> {
    let encoded = files::encode_shot(sheet, &config.screenshot)?;
    let path = files::reserve(
        pictures,
        &files::name(config, Kind::Scroll),
        encoded.format.ext(),
    )?;
    files::write_atomic(&path, &encoded.bytes).inspect_err(|_| {
        let _ = std::fs::remove_file(&path);
    })?;
    Ok(Stored {
        path,
        png: encoded.png(sheet)?,
        dims: dims(sheet.width(), sheet.height()),
    })
}

pub fn store_scroll(sheet: &RgbImage, config: &Config, t: &Strings) -> Result<Stored> {
    store_scroll_in(sheet, config, &files::pictures(config, t)?)
}

pub const PIN_PREFIX: &str = "screepy-pin-";

pub fn store_pin(img: &RgbaImage, scratch: &Path) -> Result<PathBuf> {
    let rgb = files::opaque(img);
    let bytes = files::encode(&rgb, Format::Png, 100)?;
    let stem = format!("{PIN_PREFIX}{}", files::stamp());
    let path = files::reserve(scratch, &stem, "png")?;
    files::write_atomic(&path, &bytes).inspect_err(|_| {
        let _ = std::fs::remove_file(&path);
    })?;
    Ok(path)
}

pub fn is_pin_scratch(path: &Path, scratch: &Path) -> bool {
    let ours = path
        .file_name()
        .is_some_and(|n| n.to_string_lossy().starts_with(PIN_PREFIX));
    let home = scratch
        .canonicalize()
        .unwrap_or_else(|_| scratch.to_owned());
    ours && path.parent() == Some(home.as_path())
}

pub const TEXT_PREFIX: &str = "screepy-text-";
pub const SCAN_PREFIX: &str = "screepy-scan-";

pub fn scratch_image(img: &RgbaImage, scratch: &Path, prefix: &str) -> Result<PathBuf> {
    if let Ok(entries) = std::fs::read_dir(scratch) {
        for e in entries.flatten() {
            if e.file_name().to_string_lossy().starts_with(prefix) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    let path = scratch.join(format!("{prefix}{}.png", files::stamp()));
    files::write_png(&path, img)?;
    Ok(path)
}

pub fn store_photo(
    img: &RgbaImage,
    copy_only: bool,
    config: &Config,
    t: &Strings,
) -> Result<Stored> {
    let pictures = if copy_only {
        PathBuf::new()
    } else {
        files::pictures(config, t)?
    };
    store_photo_in(img, copy_only, config, &pictures, &files::runtime_dir())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("screepy-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn picture() -> RgbaImage {
        RgbaImage::from_fn(4, 3, |x, y| {
            image::Rgba([x as u8 * 60, y as u8 * 80, 9, 255])
        })
    }

    #[test]
    fn saved_photos_land_in_pictures_and_keep_a_png_for_the_clipboard() {
        let pictures = dir("deliver-pictures");
        let scratch = dir("deliver-scratch");
        let mut config = Config::default();
        config.screenshot.format = Format::Jpeg;
        let stored = store_photo_in(&picture(), false, &config, &pictures, &scratch).unwrap();
        assert_eq!(stored.path.parent(), Some(pictures.as_path()));
        assert_eq!(stored.path.extension().unwrap(), "jpg");
        assert_eq!(stored.dims, "4 × 3");
        assert!(stored.png.starts_with(b"\x89PNG"));
        assert!(!std::fs::read(&stored.path).unwrap().starts_with(b"\x89PNG"));
        let again = store_photo_in(&picture(), false, &config, &pictures, &scratch).unwrap();
        assert_ne!(again.path, stored.path);
        assert_eq!(std::fs::read_dir(&scratch).unwrap().count(), 0);
        std::fs::remove_dir_all(&pictures).unwrap();
        std::fs::remove_dir_all(&scratch).unwrap();
    }

    #[test]
    fn scrolling_captures_land_in_pictures() {
        let pictures = dir("deliver-scroll");
        let config = Config::default();
        let sheet = RgbImage::from_fn(6, 40, |x, y| image::Rgb([x as u8, y as u8, 7]));
        let stored = store_scroll_in(&sheet, &config, &pictures).unwrap();
        assert_eq!(stored.path.parent(), Some(pictures.as_path()));
        assert_eq!(stored.dims, "6 × 40");
        assert!(stored.png.starts_with(b"\x89PNG"));
        let again = store_scroll_in(&sheet, &config, &pictures).unwrap();
        assert_ne!(again.path, stored.path);
        std::fs::remove_dir_all(&pictures).unwrap();
    }

    #[test]
    fn pinned_edits_live_in_the_scratch_dir_until_the_pin_closes() {
        let scratch = dir("deliver-pins").canonicalize().unwrap();
        let path = store_pin(&picture(), &scratch).unwrap();
        assert!(std::fs::read(&path).unwrap().starts_with(b"\x89PNG"));
        assert!(is_pin_scratch(&path, &scratch));
        assert!(!is_pin_scratch(&scratch.join("shot.png"), &scratch));
        assert!(!is_pin_scratch(
            Path::new("/elsewhere/screepy-pin-1.png"),
            &scratch
        ));
        std::fs::remove_dir_all(&scratch).unwrap();
    }

    #[test]
    fn scratch_images_replace_the_earlier_one_of_their_kind() {
        let scratch = dir("deliver-scan");
        let first = scratch.join("screepy-text-old.png");
        std::fs::write(&first, b"x").unwrap();
        std::fs::write(scratch.join("screepy-scan-old.png"), b"x").unwrap();
        let path = scratch_image(&picture(), &scratch, TEXT_PREFIX).unwrap();
        assert!(path.exists() && !first.exists());
        assert!(scratch.join("screepy-scan-old.png").exists());
        std::fs::remove_dir_all(&scratch).unwrap();
    }

    #[test]
    fn copies_stay_in_the_scratch_dir_and_replace_each_other() {
        let pictures = dir("deliver-none");
        let scratch = dir("deliver-clips");
        std::fs::write(scratch.join("screepy-clip-old.png"), b"x").unwrap();
        std::fs::write(scratch.join("screepy.sock.lock"), b"").unwrap();
        let config = Config::default();
        let stored = store_photo_in(&picture(), true, &config, &pictures, &scratch).unwrap();
        assert_eq!(stored.path.parent(), Some(scratch.as_path()));
        assert_eq!(std::fs::read(&stored.path).unwrap(), stored.png);
        assert!(!scratch.join("screepy-clip-old.png").exists());
        assert!(scratch.join("screepy.sock.lock").exists());
        assert_eq!(std::fs::read_dir(&pictures).unwrap().count(), 0);
        std::fs::remove_dir_all(&pictures).unwrap();
        std::fs::remove_dir_all(&scratch).unwrap();
    }
}
