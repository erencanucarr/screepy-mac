use anyhow::{Result, bail};
use image::{Rgba, RgbaImage};

use super::{OutputInfo, compose};
use crate::geom::PixelRect;

#[derive(Clone, Copy, Debug)]
pub struct Bgra<'a> {
    pub width: u32,
    pub height: u32,
    pub bytes: &'a [u8],
}

impl<'a> Bgra<'a> {
    pub fn new(width: u32, height: u32, bytes: &'a [u8]) -> Option<Self> {
        (width > 0 && height > 0 && bytes.len() == width as usize * height as usize * 4).then_some(
            Self {
                width,
                height,
                bytes,
            },
        )
    }

    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let x = x.min(self.width - 1) as usize;
        let y = y.min(self.height - 1) as usize;
        let at = (y * self.width as usize + x) * 4;
        let p = &self.bytes[at..at + 4];
        [p[2], p[1], p[0], p[3]]
    }

    pub fn crop(&self, c: PixelRect) -> Option<RgbaImage> {
        let x = c.x.min(self.width);
        let y = c.y.min(self.height);
        let w = c.w.min(self.width - x);
        let h = c.h.min(self.height - y);
        if w == 0 || h == 0 {
            return None;
        }
        let mut out = Vec::with_capacity(w as usize * h as usize * 4);
        let stride = self.width as usize * 4;
        for row in y..y + h {
            let start = row as usize * stride + x as usize * 4;
            for p in self.bytes[start..start + w as usize * 4].as_chunks::<4>().0 {
                out.extend_from_slice(&[p[2], p[1], p[0], p[3]]);
            }
        }
        RgbaImage::from_raw(w, h, out)
    }

    pub fn to_rgba(&self) -> Option<RgbaImage> {
        self.crop(PixelRect {
            x: 0,
            y: 0,
            w: self.width,
            h: self.height,
        })
    }
}

pub fn unpad(bytes: &[u8], stride: usize, width: u32, height: u32) -> Result<Vec<u8>> {
    let row = width as usize * 4;
    let rows = height as usize;
    if row == 0 || rows == 0 {
        bail!("the frame is empty");
    }
    if stride < row || bytes.len() < stride * (rows - 1) + row {
        bail!(
            "the frame buffer is too short: {} bytes for {width}x{height} with a stride of {stride}",
            bytes.len()
        );
    }
    if stride == row {
        return Ok(bytes[..row * rows].to_vec());
    }
    let mut out = Vec::with_capacity(row * rows);
    for y in 0..rows {
        out.extend_from_slice(&bytes[y * stride..y * stride + row]);
    }
    Ok(out)
}

pub fn swap_red_blue(bytes: &mut [u8]) {
    for p in bytes.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
    }
}

pub fn desktop_px(parts: &[(&OutputInfo, Bgra<'_>)], k: Option<f64>) -> (u32, u32) {
    if let [(_, frame)] = parts {
        return (frame.width, frame.height);
    }
    let k = k.unwrap_or_else(|| sharpest(parts));
    let b = super::bounds(parts.iter().map(|p| p.0));
    (
        (b.w * k).round().max(1.0) as u32,
        (b.h * k).round().max(1.0) as u32,
    )
}

pub fn sharpest(parts: &[(&OutputInfo, Bgra<'_>)]) -> f64 {
    parts
        .iter()
        .map(|(o, f)| f64::from(f.width) / o.width.max(1.0))
        .fold(f64::MIN_POSITIVE, f64::max)
}

pub fn desktop(parts: &[(&OutputInfo, Bgra<'_>)], k: Option<f64>) -> Option<RgbaImage> {
    if let [(_, frame)] = parts {
        return frame.to_rgba();
    }
    if parts.is_empty() {
        return None;
    }
    let k = k.unwrap_or_else(|| sharpest(parts));
    let images: Vec<RgbaImage> = parts
        .iter()
        .map(|(_, f)| f.to_rgba())
        .collect::<Option<_>>()?;
    let refs: Vec<(&OutputInfo, &RgbaImage)> =
        parts.iter().map(|p| p.0).zip(images.iter()).collect();
    Some(compose(&refs, k))
}

pub fn crop_desktop(
    parts: &[(&OutputInfo, Bgra<'_>)],
    k: Option<f64>,
    crop: PixelRect,
) -> Option<RgbaImage> {
    if let [(_, frame)] = parts {
        return frame.crop(crop);
    }
    let all = desktop(parts, k)?;
    let x = crop.x.min(all.width());
    let y = crop.y.min(all.height());
    let w = crop.w.min(all.width() - x);
    let h = crop.h.min(all.height() - y);
    if w == 0 || h == 0 {
        return None;
    }
    Some(image::imageops::crop_imm(&all, x, y, w, h).to_image())
}

pub fn hex(rgba: [u8; 4]) -> String {
    let Rgba([r, g, b, _]) = Rgba(rgba);
    format!("#{r:02X}{g:02X}{b:02X}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn out(name: &str, x: f64, y: f64, w: f64, h: f64) -> OutputInfo {
        OutputInfo {
            name: name.into(),
            x,
            y,
            width: w,
            height: h,
        }
    }

    fn solid(w: u32, h: u32, bgra: [u8; 4]) -> Vec<u8> {
        bgra.repeat(w as usize * h as usize)
    }

    #[test]
    fn pixels_come_back_as_rgba() {
        let mut bytes = solid(3, 2, [10, 20, 30, 255]);
        bytes[4 * 4..4 * 4 + 4].copy_from_slice(&[1, 2, 3, 255]);
        let f = Bgra::new(3, 2, &bytes).unwrap();
        assert_eq!(f.pixel(0, 0), [30, 20, 10, 255]);
        assert_eq!(f.pixel(1, 1), [3, 2, 1, 255]);
        assert_eq!(f.pixel(99, 99), [30, 20, 10, 255]);
        assert_eq!(hex(f.pixel(1, 1)), "#030201");
        assert!(Bgra::new(3, 2, &bytes[1..]).is_none());
        assert!(Bgra::new(0, 2, &[]).is_none());
    }

    #[test]
    fn crop_is_clamped_to_the_frame() {
        let mut bytes = solid(4, 4, [0, 0, 0, 255]);
        bytes[(2 * 4 + 3) * 4..(2 * 4 + 3) * 4 + 4].copy_from_slice(&[9, 8, 7, 255]);
        let f = Bgra::new(4, 4, &bytes).unwrap();
        let c = f
            .crop(PixelRect {
                x: 3,
                y: 2,
                w: 10,
                h: 10,
            })
            .unwrap();
        assert_eq!(c.dimensions(), (1, 2));
        assert_eq!(c.get_pixel(0, 0).0, [7, 8, 9, 255]);
        assert!(
            f.crop(PixelRect {
                x: 4,
                y: 0,
                w: 1,
                h: 1
            })
            .is_none()
        );
        assert_eq!(f.to_rgba().unwrap().dimensions(), (4, 4));
    }

    #[test]
    fn row_padding_is_removed() {
        let padded = [
            1, 2, 3, 4, 5, 6, 7, 8, 0, 0, 0, 0, 9, 10, 11, 12, 13, 14, 15, 16, 0, 0,
        ];
        assert_eq!(
            unpad(&padded, 12, 2, 2).unwrap(),
            [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]
        );
        assert_eq!(unpad(&padded[..8], 8, 2, 1).unwrap(), padded[..8]);
        assert!(unpad(&padded, 12, 2, 3).is_err());
        assert!(unpad(&padded, 4, 2, 2).is_err());
        assert!(unpad(&[], 0, 0, 0).is_err());
        let mut px = [1, 2, 3, 4, 5, 6, 7, 8];
        swap_red_blue(&mut px);
        assert_eq!(px, [3, 2, 1, 4, 7, 6, 5, 8]);
    }

    #[test]
    fn one_display_is_cropped_without_composing() {
        let a = out("A", 0.0, 0.0, 2.0, 2.0);
        let bytes = solid(4, 4, [1, 2, 3, 255]);
        let parts = [(&a, Bgra::new(4, 4, &bytes).unwrap())];
        assert_eq!(desktop_px(&parts, Some(1.0)), (4, 4));
        let img = crop_desktop(
            &parts,
            None,
            PixelRect {
                x: 1,
                y: 1,
                w: 2,
                h: 3,
            },
        )
        .unwrap();
        assert_eq!(img.dimensions(), (2, 3));
        assert_eq!(img.get_pixel(0, 0).0, [3, 2, 1, 255]);
    }

    #[test]
    fn mixed_scales_compose_at_the_asked_scale() {
        let a = out("A", -4.0, 0.0, 4.0, 2.0);
        let b = out("B", 0.0, 0.0, 2.0, 2.0);
        let ba = solid(4, 2, [0, 0, 255, 255]);
        let bb = solid(4, 4, [255, 0, 0, 255]);
        let parts = [
            (&a, Bgra::new(4, 2, &ba).unwrap()),
            (&b, Bgra::new(4, 4, &bb).unwrap()),
        ];
        assert_eq!(sharpest(&parts), 2.0);
        assert_eq!(desktop_px(&parts, None), (12, 4));
        assert_eq!(desktop_px(&parts, Some(1.0)), (6, 2));
        let all = desktop(&parts, None).unwrap();
        assert_eq!(all.dimensions(), (12, 4));
        assert_eq!(all.get_pixel(0, 0).0, [255, 0, 0, 255]);
        assert_eq!(all.get_pixel(8, 0).0, [0, 0, 255, 255]);
        let img = crop_desktop(
            &parts,
            Some(1.0),
            PixelRect {
                x: 3,
                y: 0,
                w: 2,
                h: 2,
            },
        )
        .unwrap();
        assert_eq!(img.get_pixel(0, 0).0, [255, 0, 0, 255]);
        assert_eq!(img.get_pixel(1, 0).0, [0, 0, 255, 255]);
        assert!(desktop(&[], None).is_none());
    }
}
