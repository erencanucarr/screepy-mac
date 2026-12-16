use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

use anyhow::Result;
use image::{RgbImage, RgbaImage};

use super::stitch::{Step, Stitch};
use crate::i18n::Strings;

pub const RUN: u8 = 0;
pub const DONE: u8 = 1;
pub const CANCEL: u8 = 2;

pub const MIN_INTERVAL: u64 = 30;
const MAX_FAILS: u32 = 5;

#[derive(Clone, Debug, PartialEq)]
pub enum Update {
    Frame {
        rows: u32,
        preview: Option<RgbaImage>,
    },
    State(Step),
    Saving,
    Failed,
}

pub fn interval(ms: u32) -> Duration {
    Duration::from_millis(u64::from(ms).max(MIN_INTERVAL))
}

fn pause(ctl: &AtomicU8, until: Instant) -> u8 {
    loop {
        let c = ctl.load(Ordering::Relaxed);
        let now = Instant::now();
        if c != RUN || now >= until {
            return c;
        }
        std::thread::sleep((until - now).min(Duration::from_millis(10)));
    }
}

/// Captures the area again and again and stitches what scrolled past, until `ctl` says
/// DONE or CANCEL or the sheet is full. Returns the sheet unless the run was cancelled
/// or failed.
pub fn work(
    mut grab: impl FnMut() -> Result<RgbaImage>,
    interval: Duration,
    max_height: u32,
    ctl: &AtomicU8,
    mut emit: impl FnMut(Update),
) -> Option<RgbImage> {
    let mut st = Stitch::new(max_height);
    let mut fails = 0;
    let mut last = None;
    loop {
        let t0 = Instant::now();
        match grab() {
            Err(e) => {
                crate::log_error!("{e:#}");
                fails += 1;
                if fails >= MAX_FAILS {
                    emit(Update::Failed);
                    return None;
                }
            }
            Ok(img) => {
                fails = 0;
                let before = st.height();
                let m = st.push(&img);
                if st.height() != before || before == 0 || m.step == Step::Grow {
                    emit(Update::Frame {
                        rows: st.height(),
                        preview: st.preview(),
                    });
                    last = Some(Step::Moved);
                } else if last != Some(m.step) {
                    emit(Update::State(m.step));
                    last = Some(m.step);
                }
                if st.full() {
                    break;
                }
            }
        }
        match pause(ctl, t0 + interval) {
            CANCEL => return None,
            DONE => break,
            _ => {}
        }
    }
    if ctl.load(Ordering::Relaxed) == CANCEL {
        return None;
    }
    emit(Update::Saving);
    let sheet = st.into_image();
    if sheet.is_none() {
        emit(Update::Failed);
    }
    sheet
}

// ---- what the control panel shows

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Waiting,
    Running,
    Saving,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finish {
    Nothing,
    Cancel,
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Panel {
    pub phase: Phase,
    pub status: Step,
    pub rows: u32,
}

impl Default for Panel {
    fn default() -> Self {
        Panel {
            phase: Phase::Waiting,
            status: Step::Same,
            rows: 0,
        }
    }
}

impl Panel {
    pub fn lost(&self) -> bool {
        self.status == Step::Lost
    }

    pub fn saving(&self) -> bool {
        self.phase == Phase::Saving
    }

    pub fn status_text(&self, t: &Strings) -> &'static str {
        if self.saving() {
            return t.scroll_saving;
        }
        match self.status {
            Step::Up => t.scroll_up,
            Step::Lost => t.scroll_lost,
            _ => t.scroll_down,
        }
    }

    pub fn label(&self, t: &Strings) -> String {
        match self.status {
            Step::Up | Step::Lost => self.status_text(t).to_owned(),
            _ if self.saving() => self.status_text(t).to_owned(),
            _ if self.rows > 0 => (t.scroll_height)(self.rows),
            _ => self.status_text(t).to_owned(),
        }
    }

    /// The longest text the label can show, for sizing.
    pub fn widest(t: &Strings, max_height: u32) -> String {
        [
            t.scroll_down.to_owned(),
            t.scroll_up.to_owned(),
            t.scroll_lost.to_owned(),
            t.scroll_saving.to_owned(),
            (t.scroll_height)(max_height.max(99_999)),
        ]
        .into_iter()
        .max_by_key(|s| s.chars().count())
        .unwrap_or_default()
    }

    pub fn begin(&mut self) {
        if self.phase == Phase::Waiting {
            self.phase = Phase::Running;
        }
    }

    pub fn on(&mut self, update: &Update) {
        match update {
            Update::Frame { rows, .. } => {
                self.rows = *rows;
                self.status = Step::Moved;
            }
            Update::State(step) => self.status = *step,
            Update::Saving => self.phase = Phase::Saving,
            Update::Failed => {}
        }
    }

    pub fn finish(&mut self) -> Finish {
        match self.phase {
            Phase::Waiting => Finish::Cancel,
            Phase::Saving => Finish::Nothing,
            Phase::Running => {
                self.phase = Phase::Saving;
                Finish::Done
            }
        }
    }

    pub fn can_cancel(&self) -> bool {
        !self.saving()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use anyhow::anyhow;

    use super::*;
    use crate::i18n::{EN, TR};

    const W: u32 = 240;
    const VH: u32 = 160;

    fn page(h: u32) -> RgbaImage {
        let mut seed = 0x2545_F491_4F6C_DD1D_u64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let mut img = RgbaImage::from_pixel(W, h, image::Rgba([246, 244, 238, 255]));
        let mut y = 0;
        while y < h {
            let line = 8 + (next() % 14) as u32;
            let mut x = 4 + (next() % 20) as u32;
            while x < W - 30 {
                let word = 6 + (next() % 50) as u32;
                let ink = (next() % 120) as u8;
                for yy in y..(y + line).min(h) {
                    for xx in x..(x + word).min(W) {
                        let n = (next() % 40) as u8;
                        img.put_pixel(xx, yy, image::Rgba([ink + n, ink, ink + n / 2, 255]));
                    }
                }
                x += word + 4 + (next() % 16) as u32;
            }
            y += line + 2 + (next() % 10) as u32;
        }
        img
    }

    fn frame(page: &RgbaImage, at: u32) -> RgbaImage {
        image::imageops::crop_imm(page, 0, at, W, VH).to_image()
    }

    #[test]
    fn scrolling_frames_become_one_sheet() {
        let page = page(900);
        let offsets = [0u32, 40, 80, 80, 130, 190, 250, 300];
        let step = Cell::new(0usize);
        let ctl = AtomicU8::new(RUN);
        let seen = RefCell::new(Vec::new());
        let sheet = work(
            || {
                let i = step.get();
                step.set(i + 1);
                if i + 1 >= offsets.len() {
                    ctl.store(DONE, Ordering::Relaxed);
                }
                Ok(frame(&page, offsets[i.min(offsets.len() - 1)]))
            },
            Duration::from_millis(1),
            0,
            &ctl,
            |u| seen.borrow_mut().push(u),
        )
        .expect("a sheet");
        assert_eq!((sheet.width(), sheet.height()), (W, VH + 300));
        for (x, y) in [(10, 5), (120, 200), (200, VH + 299)] {
            assert_eq!(sheet.get_pixel(x, y).0[..], page.get_pixel(x, y).0[..3]);
        }
        let seen = seen.into_inner();
        assert_eq!(seen.last(), Some(&Update::Saving));
        let rows: Vec<u32> = seen
            .iter()
            .filter_map(|u| match u {
                Update::Frame { rows, .. } => Some(*rows),
                _ => None,
            })
            .collect();
        assert_eq!(rows.first(), Some(&VH));
        assert_eq!(rows.last(), Some(&(VH + 300)));
        assert!(rows.windows(2).all(|w| w[0] <= w[1]));
        assert!(seen.contains(&Update::State(Step::Same)));
    }

    #[test]
    fn the_sheet_stops_at_the_maximum_height() {
        let page = page(1200);
        let at = Cell::new(0u32);
        let ctl = AtomicU8::new(RUN);
        let sheet = work(
            || {
                let y = at.get();
                at.set((y + 50).min(1000));
                Ok(frame(&page, y))
            },
            Duration::from_millis(1),
            400,
            &ctl,
            |_| {},
        )
        .expect("a sheet");
        assert_eq!(sheet.height(), 400);
        assert_eq!(ctl.load(Ordering::Relaxed), RUN, "it stopped by itself");
    }

    #[test]
    fn cancelling_or_failing_gives_no_sheet() {
        let page = page(400);
        let ctl = AtomicU8::new(RUN);
        let seen = RefCell::new(Vec::new());
        let sheet = work(
            || {
                ctl.store(CANCEL, Ordering::Relaxed);
                Ok(frame(&page, 0))
            },
            Duration::from_millis(1),
            0,
            &ctl,
            |u| seen.borrow_mut().push(u),
        );
        assert!(sheet.is_none());
        assert!(!seen.borrow().contains(&Update::Saving));

        let ctl = AtomicU8::new(RUN);
        let tries = Cell::new(0);
        let seen = RefCell::new(Vec::new());
        let sheet = work(
            || {
                tries.set(tries.get() + 1);
                Err(anyhow!("no frame"))
            },
            Duration::from_millis(1),
            0,
            &ctl,
            |u| seen.borrow_mut().push(u),
        );
        assert!(sheet.is_none());
        assert_eq!(tries.get(), 5);
        assert_eq!(*seen.borrow(), [Update::Failed]);
    }

    #[test]
    fn the_panel_tells_what_happens() {
        let mut p = Panel::default();
        assert_eq!(p.label(&EN), EN.scroll_down);
        assert_eq!(p.finish(), Finish::Cancel, "nothing was captured yet");
        p.begin();
        p.on(&Update::Frame {
            rows: 640,
            preview: None,
        });
        assert_eq!(p.label(&EN), (EN.scroll_height)(640));
        assert_eq!(p.status_text(&EN), EN.scroll_down);
        p.on(&Update::State(Step::Up));
        assert_eq!(p.label(&TR), TR.scroll_up);
        p.on(&Update::State(Step::Lost));
        assert!(p.lost());
        assert_eq!(p.label(&EN), EN.scroll_lost);
        p.on(&Update::State(Step::Same));
        assert_eq!(p.label(&EN), (EN.scroll_height)(640));
        assert!(p.can_cancel());
        assert_eq!(p.finish(), Finish::Done);
        assert_eq!(p.label(&EN), EN.scroll_saving);
        assert!(!p.can_cancel());
        assert_eq!(p.finish(), Finish::Nothing);
        let widest = Panel::widest(&EN, 20_000);
        for text in [
            EN.scroll_down,
            EN.scroll_up,
            EN.scroll_lost,
            EN.scroll_saving,
        ] {
            assert!(widest.chars().count() >= text.chars().count());
        }
        assert_eq!(interval(5), Duration::from_millis(30));
        assert_eq!(interval(120), Duration::from_millis(120));
    }
}
