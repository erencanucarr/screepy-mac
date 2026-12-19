pub mod thumb;

use crate::geom::Point;
use crate::i18n::Strings;
use crate::shot::{ResultKind, ShotResult};

pub const EDGE_GAP: f64 = 24.0;
pub const COPIED_MS: u32 = 1400;
pub const MEDIA_MS: u32 = 5000;
pub const SCAN_MS: u32 = 3200;
pub const PAD: f64 = 6.0;
pub const INFO_W: f64 = 248.0;
pub const DRAG_OUT: f64 = -28.0;

// ---- pure gesture rules

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    None,
    Horizontal,
    Vertical,
}

pub fn lock_axis(dx: f64, dy: f64) -> Axis {
    if dx.hypot(dy) < 6.0 {
        Axis::None
    } else if dx.abs() > dy.abs() {
        Axis::Horizontal
    } else {
        Axis::Vertical
    }
}

pub fn rubber(d: f64) -> f64 {
    if d > 0.0 { d } else { d * 0.2 }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Release {
    Activate,
    Dismiss,
    Delete,
    Back,
}

pub fn release(axis: Axis, dx: f64, dy: f64) -> Release {
    if axis == Axis::None {
        Release::Activate
    } else if dx > 90.0 {
        Release::Dismiss
    } else if dy > 80.0 {
        Release::Delete
    } else {
        Release::Back
    }
}

pub fn fade_out(dx: f64, dy: f64) -> f64 {
    1.0 - (dx.max(dy) / 260.0).clamp(0.0, 1.0)
}

pub fn is_media(kind: ResultKind) -> bool {
    matches!(
        kind,
        ResultKind::Photo | ResultKind::Video | ResultKind::Gif
    )
}

pub fn is_pinnable(kind: ResultKind) -> bool {
    matches!(kind, ResultKind::Photo | ResultKind::Gif)
}

pub fn status(kind: ResultKind, empty: bool, t: &Strings) -> &'static str {
    match (kind, empty) {
        (ResultKind::Text, true) => t.text_none,
        (ResultKind::Text, false) => t.text_copied,
        (ResultKind::Qr, true) => t.qr_none,
        (ResultKind::Qr, false) => t.qr_copied,
        (ResultKind::Gif, _) => t.gif_saved,
        (ResultKind::Video, _) => t.video_saved,
        (ResultKind::Copy, _) => t.photo_copied,
        (ResultKind::Photo, _) => t.photo_saved,
    }
}

pub fn status_of(r: &ShotResult, t: &Strings) -> &'static str {
    if r.restored && !r.empty {
        t.mac.hist_restored
    } else {
        status(r.kind, r.empty, t)
    }
}

pub fn wait_ms(kind: ResultKind) -> u32 {
    if is_media(kind) { MEDIA_MS } else { SCAN_MS }
}

pub fn shows_body(r: &ShotResult) -> bool {
    r.kind == ResultKind::Text && !r.empty && !r.body.is_empty()
}

pub fn room(r: &ShotResult, thumb: (f64, f64), btn: f64) -> (f64, f64) {
    let body = if shows_body(r) { 4.0 * 16.0 + 6.0 } else { 0.0 };
    let thumb_h = if thumb.1 > 0.0 { thumb.1 + 6.0 } else { 0.0 };
    (
        thumb.0.max(INFO_W) + 2.0 * PAD + 2.0,
        2.0 * PAD + 2.0 + thumb_h + 20.0 + 6.0 + body + 2.0 * 16.0 + 6.0 + btn,
    )
}

// ---- the card's pointer state

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    None,
    Moved,
    DragOut,
    Activate,
    Dismiss,
    Delete,
}

#[derive(Debug)]
pub struct Gesture {
    media: bool,
    draggable: bool,
    origin: Option<Point>,
    axis: Axis,
    pub dx: f64,
    pub dy: f64,
    pub hovered: bool,
}

impl Gesture {
    pub fn new(r: &ShotResult) -> Gesture {
        let media = is_media(r.kind);
        Gesture {
            media,
            draggable: media && (r.file.is_some() || r.image.is_some()),
            origin: None,
            axis: Axis::None,
            dx: 0.0,
            dy: 0.0,
            hovered: false,
        }
    }

    pub fn pressed(&self) -> bool {
        self.origin.is_some()
    }

    pub fn waits(&self) -> bool {
        self.hovered || self.pressed()
    }

    pub fn press(&mut self, p: Point) {
        self.origin = Some(p);
        self.axis = Axis::None;
    }

    pub fn drag(&mut self, p: Point) -> Act {
        let Some(origin) = self.origin else {
            return Act::None;
        };
        let (ox, oy) = (p.x - origin.x, p.y - origin.y);
        if self.axis == Axis::None {
            self.axis = lock_axis(ox, oy);
            if self.axis == Axis::None {
                return Act::None;
            }
        }
        let along = if self.axis == Axis::Horizontal {
            ox
        } else {
            oy
        };
        if self.draggable && along < DRAG_OUT {
            self.reset();
            return Act::DragOut;
        }
        if self.axis == Axis::Horizontal {
            self.dx = rubber(ox);
        } else {
            self.dy = rubber(oy);
        }
        Act::Moved
    }

    pub fn release(&mut self) -> Act {
        if self.origin.is_none() {
            return Act::None;
        }
        let verdict = release(self.axis, self.dx, self.dy);
        self.reset();
        match verdict {
            Release::Activate => Act::Activate,
            Release::Dismiss => Act::Dismiss,
            Release::Delete => Act::Delete,
            Release::Back => Act::Moved,
        }
    }

    pub fn reset(&mut self) {
        self.origin = None;
        self.axis = Axis::None;
        self.dx = 0.0;
        self.dy = 0.0;
    }

    pub fn opacity(&self) -> f64 {
        fade_out(self.dx, self.dy)
    }

    pub fn doom(&self) -> f64 {
        if self.media {
            (self.dy / 80.0).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn axis_locks_after_six_pixels() {
        assert_eq!(lock_axis(3.0, 3.0), Axis::None);
        assert_eq!(lock_axis(10.0, 2.0), Axis::Horizontal);
        assert_eq!(lock_axis(-2.0, -10.0), Axis::Vertical);
    }

    #[test]
    fn pulling_back_is_damped() {
        assert_eq!(rubber(50.0), 50.0);
        assert_eq!(rubber(-50.0), -10.0);
    }

    #[test]
    fn release_rules() {
        assert_eq!(release(Axis::None, 0.0, 0.0), Release::Activate);
        assert_eq!(release(Axis::Horizontal, 120.0, 0.0), Release::Dismiss);
        assert_eq!(release(Axis::Vertical, 0.0, 90.0), Release::Delete);
        assert_eq!(release(Axis::Vertical, 0.0, 40.0), Release::Back);
    }

    #[test]
    fn swipes_fade_the_card() {
        assert_eq!(fade_out(0.0, 0.0), 1.0);
        assert_eq!(fade_out(130.0, 0.0), 0.5);
        assert_eq!(fade_out(0.0, 400.0), 0.0);
    }

    #[test]
    fn only_media_can_be_pinned_or_deleted() {
        assert!(is_media(ResultKind::Video));
        assert!(!is_media(ResultKind::Copy));
        assert!(is_pinnable(ResultKind::Gif));
        assert!(!is_pinnable(ResultKind::Video));
    }

    fn photo() -> ShotResult {
        let mut r = ShotResult::new(ResultKind::Photo);
        r.file = Some("/tmp/a.png".into());
        r
    }

    #[test]
    fn a_click_activates_and_a_right_swipe_dismisses() {
        let mut g = Gesture::new(&photo());
        g.press(Point::new(10.0, 10.0));
        assert!(g.waits());
        assert_eq!(g.drag(Point::new(12.0, 11.0)), Act::None);
        assert_eq!(g.release(), Act::Activate);
        g.press(Point::new(10.0, 10.0));
        assert_eq!(g.drag(Point::new(120.0, 14.0)), Act::Moved);
        assert_eq!((g.dx, g.dy), (110.0, 0.0));
        assert!(g.opacity() < 1.0);
        assert_eq!(g.release(), Act::Dismiss);
        assert_eq!((g.dx, g.dy), (0.0, 0.0));
        assert_eq!(g.release(), Act::None);
    }

    #[test]
    fn pulling_down_deletes_media_and_a_short_pull_springs_back() {
        let mut g = Gesture::new(&photo());
        g.press(Point::new(0.0, 0.0));
        g.drag(Point::new(1.0, 40.0));
        assert_eq!(g.doom(), 0.5);
        assert_eq!(g.release(), Act::Moved);
        g.press(Point::new(0.0, 0.0));
        g.drag(Point::new(1.0, 90.0));
        assert_eq!(g.release(), Act::Delete);
        let mut text = Gesture::new(&ShotResult::new(ResultKind::Text));
        text.press(Point::new(0.0, 0.0));
        text.drag(Point::new(0.0, 90.0));
        assert_eq!(text.doom(), 0.0);
    }

    #[test]
    fn pulling_up_or_left_drags_the_file_out() {
        let mut g = Gesture::new(&photo());
        g.press(Point::new(100.0, 100.0));
        assert_eq!(g.drag(Point::new(100.0, 60.0)), Act::DragOut);
        assert!(!g.pressed());
        g.press(Point::new(100.0, 100.0));
        assert_eq!(g.drag(Point::new(60.0, 100.0)), Act::DragOut);
        let mut text = Gesture::new(&ShotResult::new(ResultKind::Text));
        text.press(Point::new(100.0, 100.0));
        assert_eq!(text.drag(Point::new(100.0, 60.0)), Act::Moved);
        assert_eq!(text.dy, -8.0);
    }

    #[test]
    fn the_card_waits_while_hovered_and_scans_leave_sooner() {
        let mut g = Gesture::new(&photo());
        assert!(!g.waits());
        g.hovered = true;
        assert!(g.waits());
        assert_eq!(wait_ms(ResultKind::Photo), MEDIA_MS);
        assert_eq!(wait_ms(ResultKind::Qr), SCAN_MS);
        assert_eq!(wait_ms(ResultKind::Copy), SCAN_MS);
    }

    #[test]
    fn a_restored_card_says_where_it_came_from() {
        use crate::i18n::{EN, TR};
        let mut r = photo();
        assert_eq!(status_of(&r, &EN), EN.photo_saved);
        r.restored = true;
        assert_eq!(status_of(&r, &EN), "From the history · click to open");
        assert_eq!(status_of(&r, &TR), TR.mac.hist_restored);
        r.kind = ResultKind::Copy;
        assert_eq!(status_of(&r, &EN), EN.mac.hist_restored);
    }

    #[test]
    fn text_results_make_room_for_their_body() {
        let mut r = ShotResult::new(ResultKind::Text);
        let plain = room(&r, (0.0, 0.0), 30.0);
        r.body = "hello".into();
        let with_body = room(&r, (0.0, 0.0), 30.0);
        assert!(with_body.1 > plain.1);
        assert_eq!(plain.0, INFO_W + 14.0);
        assert_eq!(room(&photo(), (300.0, 172.0), 30.0).0, 314.0);
    }
}
