use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use anyhow::{Context, Result, anyhow};
use image::codecs::gif::GifDecoder;
use image::{AnimationDecoder, ImageFormat, ImageReader, RgbaImage};

pub const MIN_DELAY_MS: u32 = 20;
pub const SLOW_DELAY_MS: u32 = 100;

pub fn frame_delay(numer: u32, denom: u32) -> u32 {
    let ms = numer.checked_div(denom).unwrap_or(0);
    if ms < MIN_DELAY_MS { SLOW_DELAY_MS } else { ms }
}

fn is_gif(path: &Path) -> Result<bool> {
    let reader = ImageReader::open(path)
        .with_context(|| format!("cannot open {}", path.display()))?
        .with_guessed_format()?;
    Ok(reader.format() == Some(ImageFormat::Gif))
}

pub const FRAME_BUDGET: usize = 160 << 20;

pub fn thin<I>(frames: I, budget: usize) -> Result<Vec<(RgbaImage, u32)>>
where
    I: Iterator<Item = Result<(RgbaImage, u32)>>,
{
    let mut kept: Vec<(RgbaImage, u32)> = Vec::new();
    let mut stride = 1usize;
    let mut bytes = 0usize;
    for (i, frame) in frames.enumerate() {
        let (img, delay) = frame?;
        if i % stride != 0 {
            if let Some(last) = kept.last_mut() {
                last.1 = last.1.saturating_add(delay);
            }
            continue;
        }
        bytes += img.as_raw().len();
        kept.push((img, delay));
        while bytes > budget && kept.len() > 1 {
            let mut merged = Vec::with_capacity(kept.len() / 2 + 1);
            let mut it = kept.into_iter();
            while let Some((img, d)) = it.next() {
                let extra = it.next().map_or(0, |n| n.1);
                merged.push((img, d.saturating_add(extra)));
            }
            kept = merged;
            stride *= 2;
            bytes = kept.iter().map(|k| k.0.as_raw().len()).sum();
        }
    }
    Ok(kept)
}

pub fn decode_frames(path: &Path) -> Result<Vec<(RgbaImage, u32)>> {
    if is_gif(path)? {
        let decoder = GifDecoder::new(BufReader::new(File::open(path)?))?;
        let frames = decoder.into_frames().map(|f| {
            let f = f?;
            let (n, d) = f.delay().numer_denom_ms();
            Ok((f.into_buffer(), frame_delay(n, d)))
        });
        let out = thin(frames, FRAME_BUDGET)?;
        if !out.is_empty() {
            return Ok(out);
        }
    }
    Ok(vec![(first_frame(path)?, 0)])
}

pub fn probe(path: &Path) -> Result<()> {
    let sniffed = ImageReader::open(path)
        .with_context(|| format!("cannot open {}", path.display()))?
        .with_guessed_format()
        .ok()
        .filter(|r| r.format().is_some())
        .and_then(|r| r.into_dimensions().ok());
    if sniffed.is_some_and(|(w, h)| w > 0 && h > 0) {
        return Ok(());
    }
    Err(anyhow!("not an image: {}", path.display()))
}

pub fn first_frame(path: &Path) -> Result<RgbaImage> {
    let img = ImageReader::open(path)
        .with_context(|| format!("cannot open {}", path.display()))?
        .with_guessed_format()?
        .decode()
        .with_context(|| format!("cannot decode {}", path.display()))?;
    Ok(img.to_rgba8())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gif_delays_follow_browsers() {
        assert_eq!(frame_delay(0, 1), SLOW_DELAY_MS);
        assert_eq!(frame_delay(10, 1), SLOW_DELAY_MS);
        assert_eq!(frame_delay(70, 1), 70);
        assert_eq!(frame_delay(1, 0), SLOW_DELAY_MS);
    }

    #[test]
    fn thinning_keeps_memory_and_duration_bounded() {
        let frame = |i: u8| Ok((RgbaImage::from_pixel(2, 2, image::Rgba([i, 0, 0, 255])), 10));
        let all = thin((0..10).map(frame), 1000).unwrap();
        assert_eq!(all.len(), 10);
        let few = thin((0..10).map(frame), 16 * 3).unwrap();
        assert!(few.len() <= 3);
        assert_eq!(few.iter().map(|f| f.1).sum::<u32>(), 100);
        assert_eq!(few[0].0.get_pixel(0, 0).0[0], 0);
        assert_eq!(few[1].0.get_pixel(0, 0).0[0], 4);
        let one = thin((0..5).map(frame), 1).unwrap();
        assert_eq!(one.len(), 1);
        assert_eq!(one[0].1, 50);
    }

    #[test]
    fn decodes_png_and_gif() {
        let dir = std::env::temp_dir().join(format!("screepy-load-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let png = dir.join("a.png");
        RgbaImage::from_pixel(4, 3, image::Rgba([1, 2, 3, 255]))
            .save(&png)
            .unwrap();
        let frames = decode_frames(&png).unwrap();
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].0.dimensions(), (4, 3));

        let gif = dir.join("b.gif");
        {
            let mut enc = image::codecs::gif::GifEncoder::new(File::create(&gif).unwrap());
            let mk = |c| {
                image::Frame::from_parts(
                    RgbaImage::from_pixel(2, 2, image::Rgba([c, 0, 0, 255])),
                    0,
                    0,
                    image::Delay::from_numer_denom_ms(50, 1),
                )
            };
            enc.encode_frames(vec![mk(10), mk(200)]).unwrap();
        }
        let frames = decode_frames(&gif).unwrap();
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[1].1, 50);
        assert!(decode_frames(&dir.join("missing.png")).is_err());
        assert!(probe(&png).is_ok());
        assert!(probe(&gif).is_ok());
        assert!(probe(&dir.join("missing.png")).is_err());
        let text = dir.join("c.png");
        std::fs::write(&text, "definitely not an image\n").unwrap();
        assert!(probe(&text).is_err());
        let empty = dir.join("d.gif");
        std::fs::write(&empty, b"").unwrap();
        assert!(probe(&empty).is_err());
        let torn = dir.join("e.png");
        std::fs::write(&torn, &std::fs::read(&png).unwrap()[..12]).unwrap();
        assert!(probe(&torn).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
