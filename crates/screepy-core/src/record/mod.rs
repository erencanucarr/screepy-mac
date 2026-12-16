pub mod gif;
pub mod mix;

use crate::capture::OutputInfo;
use crate::config::{Config, Highlight};
use crate::geom::{PixelRect, Point, Rect};
use crate::i18n::Strings;
use crate::scroll::place;
use crate::shot::Kind;
use crate::theme::Color;

#[derive(Clone, Debug, PartialEq)]
pub struct RecordRequest {
    pub kind: Kind,
    pub output: OutputInfo,
    pub area: Rect,
    pub crop: PixelRect,
    pub k: f64,
    pub full: bool,
    pub delay: u32,
    pub audio: bool,
    pub mic: bool,
}

impl RecordRequest {
    pub fn screen(&self) -> Rect {
        Rect::new(0.0, 0.0, self.output.width, self.output.height)
    }

    pub fn shown(&self) -> Rect {
        if self.full { self.screen() } else { self.area }
    }
}

// ---- audio

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Audio {
    pub system: bool,
    pub mic: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lost {
    Mic,
    All,
}

impl Audio {
    pub fn of(req: &RecordRequest) -> Audio {
        let video = req.kind == Kind::Video;
        Audio {
            system: video && req.audio,
            mic: video && req.mic,
        }
    }

    pub fn any(&self) -> bool {
        self.system || self.mic
    }

    pub fn both(&self) -> bool {
        self.system && self.mic
    }

    pub fn degrade(&mut self) -> Option<Lost> {
        if self.both() {
            self.mic = false;
            return Some(Lost::Mic);
        }
        if self.any() {
            *self = Self::default();
            return Some(Lost::All);
        }
        None
    }
}

// ---- microphone switch

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    NoTrack,
    Fixed,
    Lost,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MicView {
    Hidden,
    On,
    Off,
    Locked { on: bool, why: Why },
}

impl MicView {
    pub fn initial(kind: Kind, audio: bool, mic: bool) -> Self {
        match (kind, audio, mic) {
            (Kind::Video, _, true) => Self::On,
            (Kind::Video, true, false) => Self::Off,
            (Kind::Video, false, false) => Self::Locked {
                on: false,
                why: Why::NoTrack,
            },
            _ => Self::Hidden,
        }
    }

    pub fn at_begin(self, native: bool) -> Self {
        match self {
            Self::Off if native => Self::Locked {
                on: false,
                why: Why::NoTrack,
            },
            other => other,
        }
    }

    pub fn clicked(self) -> Self {
        match self {
            Self::On => Self::Off,
            Self::Off => Self::On,
            other => other,
        }
    }

    pub fn on(self) -> bool {
        matches!(self, Self::On | Self::Locked { on: true, .. })
    }

    pub fn switchable(self) -> bool {
        matches!(self, Self::On | Self::Off)
    }

    pub fn locked(self, on: bool, why: Why) -> Self {
        match self {
            Self::Hidden => Self::Hidden,
            _ => Self::Locked { on, why },
        }
    }

    pub fn fixed(self) -> Self {
        self.locked(self.on(), Why::Fixed)
    }

    pub fn icon(self) -> &'static str {
        if self.on() { "mic" } else { "mic-off" }
    }
}

pub fn mic_tip(t: &Strings, view: MicView) -> &'static str {
    match view {
        MicView::Hidden => "",
        MicView::On => t.mic_live,
        MicView::Off => t.mic_idle,
        MicView::Locked {
            why: Why::NoTrack, ..
        } => t.mic_no_track,
        MicView::Locked {
            why: Why::Fixed, ..
        } => t.mic_fixed,
        MicView::Locked { why: Why::Lost, .. } => t.mic_gone,
    }
}

pub fn clock(s: u32) -> String {
    format!("{}:{:02}", s / 60, s % 60)
}

// ---- encoding

pub const H264_MAX: (u32, u32) = (4096, 2304);
pub const BIT_RATE: (u32, u32) = (400_000, 60_000_000);
/// The limit over the average, as a fraction.
pub const RATE_CAP: (u32, u32) = (3, 2);
const BITS_PER_PIXEL: f64 = 0.04;
const CRF_ANCHOR: f64 = 23.0;

pub fn even(pixels: u32) -> u32 {
    (pixels.max(2) / 2) * 2
}

/// The frame size of the recording: the cropped pixels, made even, scaled down when they
/// exceed what H.264 encoders take.
pub fn video_size(crop: &PixelRect) -> (u32, u32) {
    let (w, h) = (f64::from(crop.w.max(2)), f64::from(crop.h.max(2)));
    let fit = (f64::from(H264_MAX.0) / w)
        .min(f64::from(H264_MAX.1) / h)
        .min(1.0);
    (
        even((w * fit).floor() as u32),
        even((h * fit).floor() as u32),
    )
}

/// `video.quality` is an x264 CRF on Linux. VideoToolbox takes an average bit rate, so the
/// value is mapped: 23 gives 0.04 bits per pixel and frame, every 6 steps down double it.
pub fn bit_rate(quality: u32, size: (u32, u32), fps: u32) -> u32 {
    let per_second = f64::from(size.0) * f64::from(size.1) * f64::from(fps.max(1));
    let factor = 2f64.powf((CRF_ANCHOR - f64::from(quality.min(51))) / 6.0);
    let rate = per_second * BITS_PER_PIXEL * factor;
    rate.clamp(f64::from(BIT_RATE.0), f64::from(BIT_RATE.1))
        .round() as u32
}

/// The hard limit that goes with a bit rate: the bytes the encoder may produce in any
/// window of that many seconds. The average alone does not hold VideoToolbox back.
pub fn rate_cap(bit_rate: u32) -> (u32, u32) {
    let bytes = u64::from(bit_rate) * u64::from(RATE_CAP.0) / u64::from(RATE_CAP.1) / 8;
    (u32::try_from(bytes).unwrap_or(u32::MAX).max(1), 1)
}

fn whole_even(pixels: f64) -> u32 {
    let pixels = pixels.round().max(1.0) as u32;
    if pixels < 2 { pixels } else { pixels / 2 * 2 }
}

/// The size of the GIF and the part of the crop it shows, both in pixels. The picture
/// is at most `max_width` wide and never enlarged, and its sides are even, as the
/// height is on Linux (`scale=…:-2`). An edge that does not fit loses its last pixels
/// instead of being squeezed.
pub fn gif_fit(crop: &PixelRect, max_width: u32) -> ((u32, u32), (u32, u32)) {
    let (w, h) = (crop.w.max(1), crop.h.max(1));
    let limit = max_width.clamp(1, u32::from(u16::MAX));
    let k = (f64::from(limit) / f64::from(w))
        .min(f64::from(u16::MAX) / f64::from(h))
        .min(1.0);
    let size = (whole_even(f64::from(w) * k), whole_even(f64::from(h) * k));
    let shown = |out: u32, full: u32| ((f64::from(out) / k).round() as u32).clamp(1, full);
    (size, (shown(size.0, w), shown(size.1, h)))
}

pub fn gif_size(crop: &PixelRect, max_width: u32) -> (u32, u32) {
    gif_fit(crop, max_width).0
}

/// What the stream is asked for: the rectangle in points of the display, cut on whole
/// pixels, and the picture it is scaled to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub source: Rect,
    pub size: (u32, u32),
    pub fps: u32,
    pub bit_rate: u32,
}

pub fn source_of(crop: &PixelRect, k: f64) -> Rect {
    let k = k.max(0.01);
    Rect::new(
        f64::from(crop.x) / k,
        f64::from(crop.y) / k,
        f64::from(crop.w) / k,
        f64::from(crop.h) / k,
    )
}

pub fn shape(req: &RecordRequest, config: &Config) -> Shape {
    let source = source_of(&req.crop, req.k);
    if req.kind == Kind::Gif {
        let (size, shown) = gif_fit(&req.crop, config.gif.max_width);
        let cut = PixelRect {
            w: shown.0,
            h: shown.1,
            ..req.crop
        };
        return Shape {
            source: source_of(&cut, req.k),
            size,
            fps: config.gif.fps.max(1),
            bit_rate: 0,
        };
    }
    let size = video_size(&req.crop);
    let fps = config.video.fps.max(1);
    // An odd edge loses its last pixel instead of having the whole picture resampled.
    let trimmed = size.0 + 1 >= req.crop.w && size.1 + 1 >= req.crop.h;
    let source = if trimmed {
        let cut = PixelRect {
            w: size.0.min(req.crop.w),
            h: size.1.min(req.crop.h),
            ..req.crop
        };
        source_of(&cut, req.k)
    } else {
        source
    };
    Shape {
        source,
        size,
        fps,
        bit_rate: bit_rate(config.video.quality, size, fps),
    }
}

// ---- indicator

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seat {
    /// On the recorded display, at this point of it.
    Here(Point),
    /// On another display (index among the others), at this point of it.
    Other { index: usize, at: Point },
}

/// Where the indicator goes: beside the recorded area, else on another display, else in
/// the top right corner of the area itself. The last is fine on macOS because the
/// indicator is kept out of the stream. `top` is the height of the menu bar.
pub fn seat(
    screen: (f64, f64),
    shown: &Rect,
    bar: (f64, f64),
    others: &[(f64, f64)],
    top: f64,
) -> Seat {
    if let Some(p) = place::beside(screen, shown, bar) {
        return Seat::Here(p);
    }
    if let Some((index, (w, _))) = others.iter().enumerate().next() {
        return Seat::Other {
            index,
            at: Point::new(((w - bar.0) / 2.0).round(), top + place::GAP),
        };
    }
    let x = (shown.right() - bar.0 - place::GAP).min(screen.0 - bar.0 - place::GAP);
    let y = (shown.y + place::GAP).max(top + place::GAP);
    Seat::Here(Point::new(x.max(0.0), y.min((screen.1 - bar.1).max(0.0))))
}

// ---- spotlight

pub const SPOT_GAP: f64 = 2.0;
pub const SPOT_EDGE: f64 = 1.0;
pub const SPOT_BORDER: f64 = 2.0;
pub const SPOT_HALO: f32 = 0.55;

pub fn spot(area: &Rect, k: f64) -> Rect {
    let d = (SPOT_GAP / k.clamp(0.25, 1.0)).ceil();
    let (x, y) = (area.x.floor() - d, area.y.floor() - d);
    let (r, b) = (area.right().ceil() + d, area.bottom().ceil() + d);
    Rect::new(x, y, r - x, b - y)
}

pub fn spot_shows(spot: &Rect, screen: (f64, f64)) -> bool {
    spot.x > 0.0 || spot.y > 0.0 || spot.right() < screen.0 || spot.bottom() < screen.1
}

pub fn blend(a: Color, b: Color, t: f64) -> Color {
    let t = t.clamp(0.0, 1.0) as f32;
    let mix = |x: f32, y: f32| x + (y - x) * t;
    Color {
        r: mix(a.r, b.r),
        g: mix(a.g, b.g),
        b: mix(a.b, b.b),
        a: mix(a.a, b.a),
    }
}

pub fn marks(mode: Highlight, strength: f64) -> bool {
    match mode {
        Highlight::Dim => strength > 0.0,
        Highlight::Border => true,
        Highlight::Off => false,
    }
}

pub fn rim(spot: &Rect, width: f64) -> Rect {
    Rect::new(
        spot.x - width,
        spot.y - width,
        spot.w + 2.0 * width,
        spot.h + 2.0 * width,
    )
}

// ---- session

/// Logged when a stop or a cancel arrives before the stream was started: there is no
/// file and no card, and without this line no trace of the request either.
pub const STOPPED_EARLY: &str = "the recording was stopped before it started, nothing was saved";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Countdown,
    Starting,
    Recording,
    Saving,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tick {
    Idle,
    Shown,
    Begin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    Nothing,
    End,
    Interrupt,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StopButton {
    pub icon: &'static str,
    pub danger: bool,
    pub tip: &'static str,
    pub enabled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MicButton {
    pub icon: &'static str,
    pub tip: &'static str,
    pub on: bool,
    pub switchable: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    req: RecordRequest,
    phase: Phase,
    countdown: u32,
    elapsed: u32,
    stop_asked: bool,
    mic: MicView,
    muted: Option<String>,
    mic_lost: Option<String>,
}

impl Session {
    pub fn new(req: RecordRequest) -> Session {
        Session {
            phase: Phase::Countdown,
            countdown: req.delay,
            elapsed: 0,
            stop_asked: false,
            mic: MicView::initial(req.kind, req.audio, req.mic),
            muted: None,
            mic_lost: None,
            req,
        }
    }

    pub fn req(&self) -> &RecordRequest {
        &self.req
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn elapsed(&self) -> u32 {
        self.elapsed
    }

    pub fn mic(&self) -> MicView {
        self.mic
    }

    pub fn counts_down(&self) -> bool {
        self.phase == Phase::Countdown && self.countdown > 0
    }

    /// One second passed.
    pub fn tick(&mut self) -> Tick {
        match self.phase {
            Phase::Countdown if self.countdown > 1 => {
                self.countdown -= 1;
                Tick::Shown
            }
            Phase::Countdown => {
                self.countdown = 0;
                self.begin();
                Tick::Begin
            }
            Phase::Recording => {
                self.elapsed += 1;
                Tick::Shown
            }
            Phase::Starting | Phase::Saving => Tick::Idle,
        }
    }

    pub fn begin(&mut self) {
        self.phase = Phase::Starting;
        self.mic = self.mic.at_begin(true);
    }

    /// The stream runs. True when a stop was asked for while it was starting.
    pub fn started(&mut self) -> bool {
        if self.phase == Phase::Starting {
            self.phase = Phase::Recording;
        }
        self.stop_asked
    }

    pub fn stop(&mut self) -> Stop {
        match self.phase {
            Phase::Countdown => Stop::End,
            Phase::Starting => {
                self.stop_asked = true;
                Stop::Nothing
            }
            Phase::Recording => Stop::Interrupt,
            Phase::Saving => Stop::Nothing,
        }
    }

    /// The new state of the microphone when the click changed it.
    pub fn toggle_mic(&mut self) -> Option<bool> {
        let view = self.mic.clicked();
        if view == self.mic || self.phase == Phase::Saving {
            return None;
        }
        self.mic = view;
        Some(view.on())
    }

    pub fn muted(&mut self, why: String) {
        self.muted = Some(why);
        self.mic = self.mic.locked(false, Why::NoTrack);
    }

    pub fn mic_lost(&mut self, why: String) {
        self.mic_lost = Some(why);
        self.mic = self.mic.locked(false, Why::Lost);
    }

    pub fn mic_fixed(&mut self) {
        self.mic = self.mic.fixed();
    }

    pub fn exited(&mut self) {
        self.phase = Phase::Saving;
    }

    pub fn label(&self, t: &Strings) -> String {
        match self.phase {
            Phase::Countdown => self.countdown.to_string(),
            Phase::Starting | Phase::Recording => clock(self.elapsed),
            Phase::Saving => t.rec_saving.to_owned(),
        }
    }

    pub fn live(&self) -> bool {
        self.phase != Phase::Countdown
    }

    pub fn stop_button(&self, t: &Strings) -> StopButton {
        match self.phase {
            Phase::Countdown => StopButton {
                icon: "close",
                danger: true,
                tip: t.cancel,
                enabled: true,
            },
            phase => StopButton {
                icon: "check",
                danger: false,
                tip: t.rec_stop,
                enabled: phase != Phase::Saving,
            },
        }
    }

    pub fn mic_button(&self, t: &Strings) -> Option<MicButton> {
        if self.mic == MicView::Hidden || self.phase == Phase::Saving {
            return None;
        }
        Some(MicButton {
            icon: self.mic.icon(),
            tip: mic_tip(t, self.mic),
            on: self.mic.on(),
            switchable: self.mic.switchable(),
        })
    }

    /// What to tell the user after saving: the headline and the reason.
    pub fn notice(&mut self, t: &Strings) -> Option<(&'static str, String)> {
        let mic_lost = self.mic_lost.take();
        if let Some(why) = self.muted.take() {
            return Some((t.rec_no_audio, why));
        }
        mic_lost.map(|why| (t.rec_no_mic, why))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::geom;
    use crate::i18n::{EN, TR};

    fn req(kind: Kind, delay: u32, audio: bool, mic: bool) -> RecordRequest {
        RecordRequest {
            kind,
            output: OutputInfo {
                name: "1".into(),
                x: 0.0,
                y: 0.0,
                width: 1470.0,
                height: 956.0,
            },
            area: Rect::new(100.0, 50.0, 300.0, 200.0),
            crop: PixelRect {
                x: 200,
                y: 100,
                w: 600,
                h: 400,
            },
            k: 2.0,
            full: false,
            delay,
            audio,
            mic,
        }
    }

    #[test]
    fn audio_falls_back_one_step_at_a_time() {
        let mut both = Audio::of(&req(Kind::Video, 0, true, true));
        assert!(both.both());
        assert_eq!(both.degrade(), Some(Lost::Mic));
        assert_eq!(
            both,
            Audio {
                system: true,
                mic: false
            }
        );
        assert_eq!(both.degrade(), Some(Lost::All));
        assert!(!both.any());
        assert_eq!(both.degrade(), None);
        let mut mic = Audio::of(&req(Kind::Video, 0, false, true));
        assert_eq!(mic.degrade(), Some(Lost::All));
        assert_eq!(
            Audio::of(&req(Kind::Gif, 0, true, true)),
            Audio::default(),
            "a GIF has no sound"
        );
    }

    #[test]
    fn the_microphone_button_follows_its_rules() {
        let no_track = MicView::Locked {
            on: false,
            why: Why::NoTrack,
        };
        assert_eq!(MicView::initial(Kind::Video, true, true), MicView::On);
        assert_eq!(MicView::initial(Kind::Video, false, true), MicView::On);
        assert_eq!(MicView::initial(Kind::Video, true, false), MicView::Off);
        assert_eq!(MicView::initial(Kind::Video, false, false), no_track);
        assert_eq!(MicView::initial(Kind::Gif, true, true), MicView::Hidden);
        assert_eq!(MicView::On.clicked(), MicView::Off);
        assert_eq!(MicView::Off.clicked(), MicView::On);
        assert_eq!(no_track.clicked(), no_track);
        assert_eq!(MicView::Hidden.clicked(), MicView::Hidden);
        assert_eq!(MicView::Off.at_begin(true), no_track);
        assert_eq!(MicView::Off.at_begin(false), MicView::Off);
        assert_eq!(MicView::On.at_begin(true), MicView::On);
        assert_eq!(
            MicView::On.fixed(),
            MicView::Locked {
                on: true,
                why: Why::Fixed
            }
        );
        assert!(MicView::On.fixed().on() && !MicView::On.fixed().switchable());
        assert_eq!(MicView::On.fixed().clicked(), MicView::On.fixed());
        let lost = MicView::On.locked(false, Why::Lost);
        assert!(!lost.on() && !lost.switchable());
        assert_eq!(lost.icon(), "mic-off");
        assert_eq!(MicView::On.icon(), "mic");
        assert_eq!(MicView::Off.icon(), "mic-off");
        assert_eq!(MicView::Hidden.locked(false, Why::Lost), MicView::Hidden);
        assert_eq!(MicView::Hidden.fixed(), MicView::Hidden);
        for s in [&EN, &TR] {
            let tips = [
                mic_tip(s, MicView::On),
                mic_tip(s, MicView::Off),
                mic_tip(s, no_track),
                mic_tip(s, MicView::On.fixed()),
                mic_tip(s, lost),
            ];
            for (i, a) in tips.iter().enumerate() {
                assert!(!a.is_empty());
                assert!(tips.iter().skip(i + 1).all(|b| a != b));
            }
        }
    }

    #[test]
    fn ring_stays_clear_of_the_recorded_pixels() {
        let r = spot(&Rect::new(100.0, 50.0, 300.0, 200.0), 1.0);
        assert_eq!(r, Rect::new(98.0, 48.0, 304.0, 204.0));
        assert_eq!(spot(&Rect::new(100.0, 50.0, 300.0, 200.0), 2.0), r);
        let wide = spot(&Rect::new(100.0, 50.0, 300.0, 200.0), 0.5);
        assert_eq!(wide, Rect::new(96.0, 46.0, 308.0, 208.0));
        let (ow, oh) = (1920.0_f64, 1080.0_f64);
        for k in [0.5, 0.75, 1.0, 1.25, 1.5, 1.6, 1.75, 2.0, 2.5, 3.0] {
            let (fw, fh) = ((ow * k).round() as u32, (oh * k).round() as u32);
            for step in 0..900 {
                let s = f64::from(step);
                let a = Rect::new(
                    7.0 + s * 1.3125,
                    3.0 + s * 0.6875,
                    40.0 + s * 0.4375,
                    30.0 + s * 0.3125,
                );
                let Some(c) = geom::crop(&a, ow, oh, fw, fh) else {
                    continue;
                };
                let hole = spot(&a, k);
                let px = 1.0 / k;
                let (cx, cy) = (f64::from(c.x) / k, f64::from(c.y) / k);
                let (cr, cb) = (f64::from(c.x + c.w) / k + px, f64::from(c.y + c.h) / k + px);
                assert!(
                    hole.x + px <= cx && hole.y + px <= cy,
                    "{k}: {hole:?} {c:?}"
                );
                assert!(
                    hole.right() >= cr && hole.bottom() >= cb,
                    "{k}: {hole:?} {c:?}"
                );
            }
        }
    }

    #[test]
    fn spotlight_needs_room_to_dim() {
        let screen = (1920.0, 1080.0);
        assert!(spot_shows(&Rect::new(98.0, 48.0, 304.0, 204.0), screen));
        assert!(spot_shows(&Rect::new(-2.0, -2.0, 1922.0, 600.0), screen));
        assert!(!spot_shows(
            &spot(&Rect::new(0.0, 0.0, 1920.0, 1080.0), 1.0),
            screen
        ));
        assert!(!spot_shows(
            &spot(&Rect::new(1.0, 2.0, 1918.5, 1077.0), 1.5),
            screen
        ));
    }

    #[test]
    fn highlight_decides_what_is_drawn() {
        assert!(marks(Highlight::Dim, 0.5));
        assert!(!marks(Highlight::Dim, 0.0));
        assert!(marks(Highlight::Border, 0.0));
        assert!(marks(Highlight::Border, 0.5));
        assert!(!marks(Highlight::Off, 0.5));
        let hole = spot(&Rect::new(100.0, 50.0, 300.0, 200.0), 1.0);
        let line = rim(&hole, SPOT_BORDER);
        assert_eq!(line, Rect::new(96.0, 46.0, 308.0, 208.0));
        assert_eq!(line.x + SPOT_BORDER, hole.x);
        assert_eq!(line.right() - SPOT_BORDER, hole.right());
        let read = |text: &str| Config::parse(text).unwrap();
        assert_eq!(read("").highlight(Kind::Video), Highlight::Dim);
        let c = read("[video]\nhighlight = \"border\"\ndim = 0\n[gif]\nhighlight = \"off\"\n");
        assert_eq!(c.highlight(Kind::Video), Highlight::Border);
        assert_eq!(c.highlight(Kind::Gif), Highlight::Off);
        assert_eq!(c.highlight(Kind::Photo), Highlight::Off);
        assert!(marks(c.highlight(Kind::Video), c.dim(Kind::Video)));
        assert!(Config::parse("[video]\nhighlight = \"ring\"\n").is_err());
    }

    #[test]
    fn blend_moves_between_colours() {
        let a = Color::parse("#FF102030").unwrap();
        let b = Color::parse("#00FFFFFF").unwrap();
        assert_eq!(blend(a, b, 0.0), a);
        assert_eq!(blend(a, b, 1.0), b);
        assert_eq!(blend(a, b, 7.0), b);
        assert!((blend(a, b, 0.5).a - 0.5).abs() < 1e-6);
    }

    #[test]
    fn clock_pads_seconds() {
        assert_eq!(clock(0), "0:00");
        assert_eq!(clock(9), "0:09");
        assert_eq!(clock(75), "1:15");
        assert_eq!(clock(3600), "60:00");
    }

    #[test]
    fn frames_are_even_and_fit_the_encoder() {
        let crop = |w, h| PixelRect { x: 0, y: 0, w, h };
        assert_eq!(video_size(&crop(601, 401)), (600, 400));
        assert_eq!(video_size(&crop(2940, 1912)), (2940, 1912));
        assert_eq!(video_size(&crop(1, 1)), (2, 2));
        let (w, h) = video_size(&crop(5120, 2880));
        assert!(w <= H264_MAX.0 && h <= H264_MAX.1);
        assert_eq!((w % 2, h % 2), (0, 0));
        assert!((f64::from(w) / f64::from(h) - 5120.0 / 2880.0).abs() < 0.01);
        let (w, h) = video_size(&crop(1000, 6000));
        assert!(h <= H264_MAX.1 && w >= 2);
    }

    #[test]
    fn lower_quality_numbers_mean_more_bits() {
        let size = (1920, 1080);
        let default = bit_rate(20, size, 60);
        assert!((7_000_000..8_000_000).contains(&default), "{default}");
        assert_eq!(bit_rate(23, size, 60), 4_976_640);
        let better = bit_rate(14, size, 60);
        assert!((f64::from(better) / f64::from(default) - 2.0).abs() < 0.01);
        assert!(bit_rate(30, size, 60) < default);
        assert!(bit_rate(20, size, 30) < default);
        assert_eq!(bit_rate(0, (4096, 2304), 120), BIT_RATE.1);
        assert_eq!(bit_rate(51, (64, 64), 1), BIT_RATE.0);
        assert_eq!(bit_rate(99, size, 60), bit_rate(51, size, 60));
    }

    #[test]
    fn the_limit_sits_half_above_the_average() {
        assert_eq!(rate_cap(8_000_000), (1_500_000, 1));
        assert_eq!(rate_cap(BIT_RATE.0), (75_000, 1));
        assert_eq!(rate_cap(BIT_RATE.1), (11_250_000, 1));
        assert_eq!(rate_cap(0), (1, 1));
        assert_eq!(rate_cap(u32::MAX).0, 805_306_367);
        let size = (1600, 1000);
        let caps: Vec<u32> = [18, 23, 35]
            .iter()
            .map(|q| rate_cap(bit_rate(*q, size, 60)).0 * 8)
            .collect();
        assert!(caps[0] > caps[1] && caps[1] > caps[2], "{caps:?}");
        assert_eq!(caps[1], 5_760_000, "1.5 times 3.84 Mbit/s");
    }

    #[test]
    fn a_gif_is_scaled_to_its_maximum_width() {
        let crop = |w, h| PixelRect { x: 0, y: 0, w, h };
        assert_eq!(gif_size(&crop(600, 400), 960), (600, 400));
        assert_eq!(gif_size(&crop(1920, 1080), 960), (960, 540));
        assert_eq!(gif_size(&crop(1601, 1001), 800), (800, 500));
        assert_eq!(gif_size(&crop(3, 3000), 1), (1, 1000));
        let (w, h) = gif_size(&crop(100, 200_000), 960);
        assert!(h <= u32::from(u16::MAX) && w >= 1);
        assert_eq!((w, h), (32, 65_534));
    }

    #[test]
    fn a_gif_has_even_sides() {
        let crop = |w, h| PixelRect { x: 0, y: 0, w, h };
        // 1000 rows at 320 / 1520 are 210.5: 210 as with ffmpeg's -2, not 211.
        assert_eq!(gif_fit(&crop(1520, 1000), 320), ((320, 210), (1520, 998)));
        assert_eq!(gif_fit(&crop(1520, 1000), 960), ((960, 632), (1520, 1000)));
        assert_eq!(
            gif_fit(&crop(1520, 1000), 4000),
            ((1520, 1000), (1520, 1000))
        );
        // Without scaling an odd edge loses one pixel, as in a video.
        assert_eq!(gif_fit(&crop(601, 401), 960), ((600, 400), (600, 400)));
        assert_eq!(gif_fit(&crop(601, 401), 321), ((320, 214), (599, 401)));
        assert_eq!(gif_fit(&crop(1, 1), 960), ((1, 1), (1, 1)));
        for (w, h, max) in [(1041, 777, 960), (2939, 1911, 960), (333, 4001, 100)] {
            let ((gw, gh), (sw, sh)) = gif_fit(&crop(w, h), max);
            assert!(gw % 2 == 0 && gh % 2 == 0 && gw <= max, "{gw}x{gh}");
            assert!(sw <= w && sh <= h && w - sw <= 6 && h - sh <= 6);
            let squeeze = (f64::from(gw) / f64::from(sw)) / (f64::from(gh) / f64::from(sh));
            assert!((squeeze - 1.0).abs() < 0.01, "{squeeze}");
        }
    }

    #[test]
    fn the_countdown_runs_before_the_recording_begins() {
        let mut s = Session::new(req(Kind::Video, 3, true, false));
        assert!(s.counts_down());
        assert_eq!(s.label(&EN), "3");
        assert_eq!(s.stop_button(&EN).icon, "close");
        assert!(s.stop_button(&EN).danger);
        assert!(!s.live());
        assert_eq!(s.tick(), Tick::Shown);
        assert_eq!(s.label(&EN), "2");
        assert_eq!(s.tick(), Tick::Shown);
        assert_eq!(s.tick(), Tick::Begin);
        assert_eq!(s.phase(), Phase::Starting);
        assert_eq!(s.label(&EN), "0:00");
        assert_eq!(s.tick(), Tick::Idle);
        assert!(!s.started());
        assert_eq!(s.phase(), Phase::Recording);
        assert_eq!(s.tick(), Tick::Shown);
        assert_eq!(s.tick(), Tick::Shown);
        assert_eq!(s.label(&EN), "0:02");
        assert_eq!(s.elapsed(), 2);
        assert_eq!(s.stop_button(&EN).tip, EN.rec_stop);
        assert_eq!(s.stop(), Stop::Interrupt);
        s.exited();
        assert_eq!(s.label(&TR), TR.rec_saving);
        assert!(!s.stop_button(&EN).enabled);
        assert_eq!(s.stop(), Stop::Nothing);
        assert_eq!(s.tick(), Tick::Idle);
    }

    #[test]
    fn stopping_follows_the_phase() {
        let mut waiting = Session::new(req(Kind::Gif, 5, false, false));
        assert_eq!(waiting.stop(), Stop::End);
        let mut s = Session::new(req(Kind::Video, 0, true, true));
        assert!(!s.counts_down());
        s.begin();
        assert_eq!(s.stop(), Stop::Nothing);
        assert!(s.started(), "the stop that came too early is remembered");
        assert_eq!(s.stop(), Stop::Interrupt);
    }

    #[test]
    fn the_microphone_switches_only_when_it_has_a_track() {
        let mut s = Session::new(req(Kind::Video, 0, true, true));
        s.begin();
        s.started();
        let button = s.mic_button(&EN).unwrap();
        assert!(button.on && button.switchable);
        assert_eq!(s.toggle_mic(), Some(false));
        assert_eq!(s.mic_button(&EN).unwrap().icon, "mic-off");
        assert_eq!(s.toggle_mic(), Some(true));
        s.exited();
        assert_eq!(s.toggle_mic(), None);
        assert_eq!(s.mic_button(&EN), None);

        let mut off = Session::new(req(Kind::Video, 0, true, false));
        assert_eq!(off.mic(), MicView::Off);
        off.begin();
        assert_eq!(off.toggle_mic(), None, "no track was made for it");
        assert_eq!(off.mic_button(&EN).unwrap().tip, EN.mic_no_track);
        assert!(!off.mic_button(&EN).unwrap().switchable);

        let gif = Session::new(req(Kind::Gif, 0, true, true));
        assert_eq!(gif.mic_button(&EN), None);
    }

    #[test]
    fn lost_audio_is_reported_once_after_saving() {
        let mut s = Session::new(req(Kind::Video, 0, true, true));
        s.begin();
        s.mic_lost("the microphone permission is missing".into());
        assert_eq!(s.mic_button(&EN).unwrap().tip, EN.mic_gone);
        assert_eq!(s.toggle_mic(), None);
        assert_eq!(
            s.notice(&EN),
            Some((
                EN.rec_no_mic,
                "the microphone permission is missing".to_owned()
            ))
        );
        assert_eq!(s.notice(&EN), None);
        s.mic_lost("a".into());
        s.muted("b".into());
        assert_eq!(s.notice(&EN), Some((EN.rec_no_audio, "b".to_owned())));
        assert_eq!(s.notice(&EN), None);
        let mut fixed = Session::new(req(Kind::Video, 0, true, true));
        fixed.mic_fixed();
        assert!(fixed.mic().on() && !fixed.mic().switchable());
    }

    #[test]
    fn the_stream_is_cut_on_whole_pixels() {
        let config =
            Config::parse("[video]\nfps = 30\nquality = 23\n[gif]\nfps = 12\nmaxWidth = 300\n")
                .unwrap();
        let mut r = req(Kind::Video, 0, true, false);
        r.crop = PixelRect {
            x: 201,
            y: 101,
            w: 601,
            h: 401,
        };
        let s = shape(&r, &config);
        assert_eq!(s.source, Rect::new(100.5, 50.5, 300.0, 200.0));
        assert_eq!(s.size, (600, 400));
        assert_eq!(s.fps, 30);
        assert_eq!(s.bit_rate, bit_rate(23, (600, 400), 30));
        r.kind = Kind::Gif;
        let g = shape(&r, &config);
        assert_eq!(g.size, (300, 200));
        assert_eq!((g.fps, g.bit_rate), (12, 0));
        assert_eq!(g.source, Rect::new(100.5, 50.5, 300.5, 200.5));
        let wide = Config::parse("[gif]\nmaxWidth = 960\n").unwrap();
        let g = shape(&r, &wide);
        assert_eq!(g.size, (600, 400));
        assert_eq!(g.source, Rect::new(100.5, 50.5, 300.0, 200.0));
        r.kind = Kind::Video;
        r.crop = PixelRect {
            x: 0,
            y: 0,
            w: 5120,
            h: 2880,
        };
        let big = shape(&r, &config);
        assert_eq!(big.source, Rect::new(0.0, 0.0, 2560.0, 1440.0));
        assert!(big.size.0 <= H264_MAX.0);
    }

    #[test]
    fn the_indicator_always_finds_a_seat() {
        let screen = (1470.0, 956.0);
        let bar = (150.0, 44.0);
        let area = Rect::new(100.0, 50.0, 300.0, 200.0);
        assert_eq!(
            seat(screen, &area, bar, &[], 30.0),
            Seat::Here(Point::new(412.0, 50.0))
        );
        let whole = Rect::new(0.0, 0.0, 1470.0, 956.0);
        assert_eq!(
            seat(screen, &whole, bar, &[(1920.0, 1080.0)], 30.0),
            Seat::Other {
                index: 0,
                at: Point::new(885.0, 42.0)
            }
        );
        assert_eq!(
            seat(screen, &whole, bar, &[], 30.0),
            Seat::Here(Point::new(1308.0, 42.0))
        );
        let Seat::Here(p) = seat(
            (200.0, 40.0),
            &Rect::new(0.0, 0.0, 200.0, 40.0),
            bar,
            &[],
            30.0,
        ) else {
            panic!("no other display");
        };
        assert!(p.x >= 0.0 && p.y >= 0.0);
    }

    #[test]
    fn full_screen_requests_show_the_whole_display() {
        let mut r = req(Kind::Video, 0, false, false);
        assert_eq!(r.shown(), r.area);
        r.full = true;
        assert_eq!(r.shown(), Rect::new(0.0, 0.0, 1470.0, 956.0));
    }
}
