use std::path::Path;

use anyhow::Result;
use image::RgbaImage;
use image::imageops::{self, FilterType};

use crate::geom::PixelRect;
use crate::pins::load;

pub const MAX_W: f64 = 300.0;
pub const MAX_H: f64 = 172.0;
pub const MIN_SIDE: f64 = 48.0;

pub fn frame_size(sw: f64, sh: f64, max_w: f64, max_h: f64) -> (f64, f64) {
    let aspect = if sw > 0.0 && sh > 0.0 {
        (sw / sh).clamp(0.75, 3.2)
    } else {
        max_w / max_h
    };
    let fit = (max_w / aspect).min(max_h);
    (
        (fit * aspect).round().max(MIN_SIDE),
        fit.round().max(MIN_SIDE),
    )
}

pub fn visible_part(sw: u32, sh: u32, bw: f64, bh: f64) -> PixelRect {
    if sw == 0 || sh == 0 || bw <= 0.0 || bh <= 0.0 {
        return PixelRect::default();
    }
    let k = (bw / f64::from(sw)).max(bh / f64::from(sh));
    let w = ((bw / k).round() as u32).clamp(1, sw);
    let h = ((bh / k).round() as u32).clamp(1, sh);
    PixelRect {
        x: (sw - w) / 2,
        y: 0,
        w,
        h,
    }
}

pub struct Thumb {
    pub image: RgbaImage,
    pub source: (u32, u32),
}

/// The most pixels per point a card is drawn with.
pub const STILL_DENSITY: f64 = 4.0;
/// From this reduction on the picture is averaged down in one pass.
const COARSE: u32 = 2;

/// How large a still for the card has to be: the card shows at most `frame_size`
/// points of it, so a full-screen picture is grabbed at a fraction of its size. The
/// proportions are kept and nothing is enlarged.
pub fn still_size(sw: u32, sh: u32, density: f64) -> (u32, u32) {
    if sw == 0 || sh == 0 {
        return (sw.max(1), sh.max(1));
    }
    let (w, h) = (f64::from(sw), f64::from(sh));
    let (bw, bh) = frame_size(w, h, MAX_W, MAX_H);
    let k = (bw * density / w).max(bh * density / h);
    if k >= 1.0 {
        return (sw, sh);
    }
    (
        ((w * k).ceil() as u32).clamp(1, sw),
        ((h * k).ceil() as u32).clamp(1, sh),
    )
}

/// The visible part of a picture at the size of the card. A full-screen picture is
/// tens of megabytes; it is reduced straight from the decoded pixels, without a copy
/// of the cropped part or a floating-point one in between.
pub fn shrink(img: &RgbaImage, density: f64) -> RgbaImage {
    shrink_to(img, (MAX_W, MAX_H), density)
}

pub fn shrink_to(img: &RgbaImage, (max_w, max_h): (f64, f64), density: f64) -> RgbaImage {
    let (sw, sh) = img.dimensions();
    let (bw, bh) = frame_size(f64::from(sw), f64::from(sh), max_w, max_h);
    let part = visible_part(sw, sh, bw, bh);
    let view = imageops::crop_imm(img, part.x, part.y, part.w, part.h);
    let tw = (bw * density).round() as u32;
    let th = (bh * density).round() as u32;
    if part.w <= tw || tw == 0 || th == 0 {
        view.to_image()
    } else if part.w / tw >= COARSE {
        imageops::thumbnail(&*view, tw, th)
    } else {
        imageops::resize(&*view, tw, th, FilterType::Triangle)
    }
}

pub fn make(path: &Path, density: f64) -> Result<Thumb> {
    let img = load::first_frame(path)?;
    let image = shrink(&img, density);
    Ok(Thumb {
        image,
        source: img.dimensions(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_follows_clamped_aspect() {
        assert_eq!(frame_size(1920.0, 1080.0, MAX_W, MAX_H), (300.0, 169.0));
        assert_eq!(frame_size(800.0, 8000.0, MAX_W, MAX_H), (129.0, 172.0));
        assert_eq!(frame_size(8000.0, 100.0, MAX_W, MAX_H), (300.0, 94.0));
        assert_eq!(frame_size(0.0, 0.0, MAX_W, MAX_H), (300.0, 172.0));
        assert_eq!(frame_size(10.0, 10.0, MAX_W, MAX_H), (172.0, 172.0));
    }

    #[test]
    fn tall_images_show_their_top() {
        let (bw, bh) = frame_size(800.0, 8000.0, MAX_W, MAX_H);
        let p = visible_part(800, 8000, bw, bh);
        assert_eq!((p.x, p.y, p.w), (0, 0, 800));
        assert!((f64::from(p.h) - 800.0 / 0.75).abs() <= 2.0);
    }

    #[test]
    fn wide_images_are_centred() {
        let (bw, bh) = frame_size(8000.0, 100.0, MAX_W, MAX_H);
        let p = visible_part(8000, 100, bw, bh);
        assert_eq!(p.h, 100);
        assert!((f64::from(p.w) - 319.0).abs() <= 2.0);
        assert_eq!(p.x, (8000 - p.w) / 2);
    }

    #[test]
    fn a_still_is_only_as_large_as_the_card_shows() {
        // Full screen on a 2x display: 22 MB of pixels become 3.
        let (w, h) = still_size(2940, 1912, STILL_DENSITY);
        assert_eq!((w, h), (1058, 688));
        assert!((f64::from(w) / f64::from(h) - 2940.0 / 1912.0).abs() < 0.01);
        assert_eq!(
            still_size(600, 400, STILL_DENSITY),
            (600, 400),
            "never enlarged"
        );
        // A tall strip is shown by its top at full width, so the width counts.
        let (w, h) = still_size(800, 8000, STILL_DENSITY);
        assert_eq!((w, h), (516, 5160));
        let (w, h) = still_size(8000, 100, STILL_DENSITY);
        assert_eq!((w, h), (8000, 100));
        assert_eq!(still_size(0, 10, STILL_DENSITY), (1, 10));
        // What the card cuts out of the still is as large as it is drawn.
        for (sw, sh) in [(2940, 1912), (800, 8000), (5120, 1440), (1200, 1200)] {
            let (w, h) = still_size(sw, sh, STILL_DENSITY);
            let (bw, bh) = frame_size(f64::from(w), f64::from(h), MAX_W, MAX_H);
            let part = visible_part(w, h, bw, bh);
            // Within a percent: the frame is rounded to whole points.
            assert!(f64::from(part.w) >= bw * STILL_DENSITY * 0.99 || w == sw);
        }
    }

    #[test]
    fn pictures_are_reduced_to_the_card() {
        let mut big = RgbaImage::from_pixel(2940, 1912, image::Rgba([10, 20, 30, 255]));
        for x in 0..2940 {
            big.put_pixel(x, 0, image::Rgba([250, 20, 30, 255]));
        }
        let small = shrink(&big, 4.0);
        assert_eq!(small.dimensions(), (1056, 688));
        assert_eq!(small.get_pixel(500, 400).0, [10, 20, 30, 255]);
        assert!(
            small.get_pixel(500, 0).0[0] > 10,
            "the top row is part of it"
        );
        // Less than twice as large: the finer filter.
        let near = RgbaImage::from_pixel(1500, 976, image::Rgba([1, 2, 3, 255]));
        assert_eq!(shrink(&near, 4.0).dimensions(), (1056, 688));
        let tiny = RgbaImage::from_pixel(40, 30, image::Rgba([1, 2, 3, 255]));
        assert_eq!(shrink(&tiny, 4.0).dimensions(), (40, 30));
        let tall = RgbaImage::from_pixel(100, 4000, image::Rgba([1, 2, 3, 255]));
        assert_eq!(shrink(&tall, 2.0).dimensions(), (100, 133));
        assert_eq!(
            shrink_to(&big, (208.0, 128.0), 2.0).dimensions(),
            (394, 256)
        );
        assert_eq!(
            shrink_to(&tall, (208.0, 128.0), 2.0).dimensions(),
            (100, 133)
        );
    }

    #[test]
    fn normal_images_are_whole() {
        let (bw, bh) = frame_size(1920.0, 1080.0, MAX_W, MAX_H);
        let p = visible_part(1920, 1080, bw, bh);
        assert!(p.x <= 2 && p.y == 0);
        assert!(p.w >= 1915 && p.h == 1080 || p.w == 1920 && p.h >= 1075);
    }
}
