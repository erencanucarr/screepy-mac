use std::io::Write;

use anyhow::{Context, Result, bail};
use gif::{DisposalMethod, Encoder, Frame, Repeat};

pub const SPEED: i32 = 10;
const MIN_DELAY: u64 = 2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub frames: u64,
    pub same: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Patch {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}

/// Writes a GIF frame by frame, as the frames arrive. Nothing but the last picture is
/// kept in memory: a frame is cut down to the rectangle that changed, pixels inside it
/// that stayed the same become transparent, and a frame equal to the one before only
/// makes that one last longer.
pub struct GifWriter<W: Write> {
    encoder: Encoder<W>,
    width: usize,
    height: usize,
    canvas: Vec<u8>,
    pending: Option<Frame<'static>>,
    shown_at: u64,
    written_cs: u64,
    stats: Stats,
}

fn centiseconds(ms: u64) -> u64 {
    (ms + 5) / 10
}

impl<W: Write> GifWriter<W> {
    pub fn new(out: W, width: u32, height: u32) -> Result<GifWriter<W>> {
        let (Ok(w), Ok(h)) = (u16::try_from(width), u16::try_from(height)) else {
            bail!("{width} x {height} is too large for a GIF");
        };
        if w == 0 || h == 0 {
            bail!("a GIF needs at least one pixel");
        }
        let mut encoder = Encoder::new(out, w, h, &[]).context("cannot start the GIF")?;
        encoder
            .set_repeat(Repeat::Infinite)
            .context("cannot start the GIF")?;
        Ok(GifWriter {
            encoder,
            width: usize::from(w),
            height: usize::from(h),
            canvas: Vec::new(),
            pending: None,
            shown_at: 0,
            written_cs: 0,
            stats: Stats::default(),
        })
    }

    pub fn stats(&self) -> Stats {
        self.stats
    }

    fn changed(&self, bgra: &[u8], stride: usize) -> Option<Patch> {
        let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
        for y in 0..self.height {
            let new = &bgra[y * stride..y * stride + self.width * 4];
            let old = &self.canvas[y * self.width * 4..(y + 1) * self.width * 4];
            if new == old {
                continue;
            }
            let first = new
                .as_chunks::<4>()
                .0
                .iter()
                .zip(old.as_chunks::<4>().0.iter())
                .position(|(a, b)| a[..3] != b[..3]);
            let Some(first) = first else { continue };
            let last = new
                .as_chunks::<4>()
                .0
                .iter()
                .zip(old.as_chunks::<4>().0.iter())
                .rposition(|(a, b)| a[..3] != b[..3])
                .unwrap_or(first);
            x0 = x0.min(first);
            x1 = x1.max(last);
            y0 = y0.min(y);
            y1 = y;
        }
        (x0 != usize::MAX).then(|| Patch {
            x: x0,
            y: y0,
            w: x1 - x0 + 1,
            h: y1 - y0 + 1,
        })
    }

    fn flush(&mut self, until_ms: u64) -> Result<()> {
        let Some(mut frame) = self.pending.take() else {
            return Ok(());
        };
        let end = centiseconds(until_ms).max(self.written_cs + MIN_DELAY);
        let delay = (end - self.written_cs).min(u64::from(u16::MAX));
        frame.delay = delay as u16;
        self.written_cs += delay;
        self.encoder
            .write_frame(&frame)
            .context("cannot write a GIF frame")?;
        self.stats.frames += 1;
        Ok(())
    }

    /// One frame in BGRA byte order, `stride` bytes per row, shown from `at_ms` on.
    pub fn push_bgra(&mut self, bgra: &[u8], stride: usize, at_ms: u64) -> Result<()> {
        let row = self.width * 4;
        if stride < row || bgra.len() < stride * (self.height - 1) + row {
            bail!("the frame is smaller than the GIF");
        }
        let first = self.canvas.is_empty();
        let patch = if first {
            self.canvas = vec![0; row * self.height];
            Some(Patch {
                x: 0,
                y: 0,
                w: self.width,
                h: self.height,
            })
        } else {
            self.changed(bgra, stride)
        };
        let Some(p) = patch else {
            self.stats.same += 1;
            return Ok(());
        };
        self.flush(at_ms)?;
        let mut rgba = vec![0u8; p.w * p.h * 4];
        for y in 0..p.h {
            let from = (p.y + y) * stride + p.x * 4;
            let at = (p.y + y) * row + p.x * 4;
            let new = &bgra[from..from + p.w * 4];
            let old = &mut self.canvas[at..at + p.w * 4];
            let out = &mut rgba[y * p.w * 4..(y + 1) * p.w * 4];
            for ((n, o), px) in new
                .as_chunks::<4>()
                .0
                .iter()
                .zip(old.as_chunks_mut::<4>().0.iter_mut())
                .zip(out.as_chunks_mut::<4>().0.iter_mut())
            {
                if first || n[..3] != o[..3] {
                    px.copy_from_slice(&[n[2], n[1], n[0], 255]);
                    o.copy_from_slice(n);
                }
            }
        }
        let mut frame = Frame::from_rgba_speed(p.w as u16, p.h as u16, &mut rgba, SPEED);
        frame.left = p.x as u16;
        frame.top = p.y as u16;
        frame.dispose = DisposalMethod::Keep;
        self.pending = Some(frame);
        self.shown_at = at_ms;
        Ok(())
    }

    /// Ends the file; the last frame stays until `end_ms`.
    pub fn finish(mut self, end_ms: u64) -> Result<(W, Stats)> {
        if self.pending.is_none() && self.stats.frames == 0 {
            bail!("the GIF has no frames");
        }
        self.flush(end_ms.max(self.shown_at))?;
        let stats = self.stats;
        let out = self.encoder.into_inner().context("cannot finish the GIF")?;
        Ok((out, stats))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::AnimationDecoder;
    use image::codecs::gif::GifDecoder;

    const W: usize = 40;
    const H: usize = 30;

    fn solid(b: u8, g: u8, r: u8, stride: usize) -> Vec<u8> {
        let mut out = vec![0u8; stride * H];
        for row in out.chunks_exact_mut(stride) {
            for px in row[..W * 4].as_chunks_mut::<4>().0.iter_mut() {
                px.copy_from_slice(&[b, g, r, 255]);
            }
        }
        out
    }

    fn paint(frame: &mut [u8], stride: usize, x: usize, y: usize, bgr: [u8; 3]) {
        frame[y * stride + x * 4..y * stride + x * 4 + 3].copy_from_slice(&bgr);
    }

    fn decode(bytes: &[u8]) -> Vec<(image::RgbaImage, u32)> {
        GifDecoder::new(std::io::Cursor::new(bytes))
            .unwrap()
            .into_frames()
            .map(|f| {
                let f = f.unwrap();
                let (ms, den) = f.delay().numer_denom_ms();
                (f.into_buffer(), ms / den)
            })
            .collect()
    }

    #[test]
    fn frames_keep_their_colours_and_timing() {
        let stride = W * 4 + 8;
        let mut gif = GifWriter::new(Vec::new(), W as u32, H as u32).unwrap();
        let red = solid(0, 0, 255, stride);
        gif.push_bgra(&red, stride, 0).unwrap();
        let mut dotted = red.clone();
        paint(&mut dotted, stride, 10, 5, [255, 0, 0]);
        paint(&mut dotted, stride, 20, 12, [0, 255, 0]);
        gif.push_bgra(&dotted, stride, 100).unwrap();
        let (bytes, stats) = gif.finish(400).unwrap();
        assert_eq!(stats, Stats { frames: 2, same: 0 });
        let frames = decode(&bytes);
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].1, 100);
        assert_eq!(frames[1].1, 300);
        assert_eq!(frames[0].0.dimensions(), (W as u32, H as u32));
        assert_eq!(frames[0].0.get_pixel(10, 5).0, [255, 0, 0, 255]);
        assert_eq!(frames[1].0.get_pixel(10, 5).0, [0, 0, 255, 255]);
        assert_eq!(frames[1].0.get_pixel(20, 12).0, [0, 255, 0, 255]);
        assert_eq!(
            frames[1].0.get_pixel(15, 8).0,
            [255, 0, 0, 255],
            "an unchanged pixel inside the patch shows the frame before"
        );
        assert_eq!(frames[1].0.get_pixel(0, 0).0, [255, 0, 0, 255]);
    }

    #[test]
    fn only_the_changed_rectangle_is_encoded() {
        let stride = W * 4;
        let mut gif = GifWriter::new(Vec::new(), W as u32, H as u32).unwrap();
        let base = solid(10, 20, 30, stride);
        gif.push_bgra(&base, stride, 0).unwrap();
        let mut next = base.clone();
        paint(&mut next, stride, 10, 5, [1, 2, 3]);
        paint(&mut next, stride, 20, 12, [4, 5, 6]);
        assert_eq!(
            gif.changed(&next, stride),
            Some(Patch {
                x: 10,
                y: 5,
                w: 11,
                h: 8
            })
        );
        assert_eq!(gif.changed(&base, stride), None);
        let mut alpha_only = base.clone();
        alpha_only[3] = 0;
        assert_eq!(gif.changed(&alpha_only, stride), None);
    }

    #[test]
    fn equal_frames_only_make_the_last_one_longer() {
        let stride = W * 4;
        let mut gif = GifWriter::new(Vec::new(), W as u32, H as u32).unwrap();
        let a = solid(0, 0, 0, stride);
        let b = solid(255, 255, 255, stride);
        gif.push_bgra(&a, stride, 0).unwrap();
        for at in [66, 133, 200, 266] {
            gif.push_bgra(&a, stride, at).unwrap();
        }
        gif.push_bgra(&b, stride, 333).unwrap();
        gif.push_bgra(&b, stride, 400).unwrap();
        let (bytes, stats) = gif.finish(1000).unwrap();
        assert_eq!(stats, Stats { frames: 2, same: 5 });
        let frames = decode(&bytes);
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].1, 330);
        assert_eq!(frames[1].1, 670);
        assert_eq!(frames[1].0.get_pixel(3, 3).0, [255, 255, 255, 255]);
    }

    #[test]
    fn delays_never_drift_and_never_fall_under_the_minimum() {
        let stride = W * 4;
        let mut gif = GifWriter::new(Vec::new(), W as u32, H as u32).unwrap();
        for i in 0..30u64 {
            let shade = (i * 8) as u8;
            gif.push_bgra(&solid(shade, shade, shade, stride), stride, i * 67)
                .unwrap();
        }
        let (bytes, stats) = gif.finish(30 * 67).unwrap();
        assert_eq!(stats.frames, 30);
        let frames = decode(&bytes);
        let total: u32 = frames.iter().map(|f| f.1).sum();
        assert_eq!(total, 2010);
        assert!(frames.iter().all(|f| f.1 >= 60 && f.1 <= 70));

        let mut fast = GifWriter::new(Vec::new(), W as u32, H as u32).unwrap();
        fast.push_bgra(&solid(1, 1, 1, stride), stride, 0).unwrap();
        fast.push_bgra(&solid(2, 2, 2, stride), stride, 3).unwrap();
        let (bytes, _) = fast.finish(3).unwrap();
        assert!(decode(&bytes).iter().all(|f| f.1 >= 20));
    }

    #[test]
    fn many_colours_are_reduced_to_a_palette() {
        let stride = W * 4;
        let mut frame = vec![0u8; stride * H];
        for (i, px) in frame.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, y) = ((i % W) as u8, (i / W) as u8);
            px.copy_from_slice(&[x * 6, y * 8, x.wrapping_mul(y), 255]);
        }
        let mut gif = GifWriter::new(Vec::new(), W as u32, H as u32).unwrap();
        gif.push_bgra(&frame, stride, 0).unwrap();
        let (bytes, _) = gif.finish(100).unwrap();
        let frames = decode(&bytes);
        let got = frames[0].0.get_pixel(20, 10).0;
        let want = [20u8.wrapping_mul(10), 80, 120];
        for (g, w) in got[..3].iter().zip(want) {
            assert!(g.abs_diff(w) < 40, "{got:?} is far from {want:?}");
        }
    }

    #[test]
    fn bad_sizes_and_empty_files_are_refused() {
        assert!(GifWriter::new(Vec::new(), 70_000, 10).is_err());
        assert!(GifWriter::new(Vec::new(), 0, 10).is_err());
        let empty = GifWriter::new(Vec::new(), 4, 4).unwrap();
        assert!(empty.finish(100).is_err());
        let mut small = GifWriter::new(Vec::new(), W as u32, H as u32).unwrap();
        assert!(small.push_bgra(&[0; 16], 16, 0).is_err());
        assert!(small.push_bgra(&[0; 64], 2, 0).is_err());
    }
}
