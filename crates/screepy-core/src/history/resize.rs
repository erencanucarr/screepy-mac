use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use super::panel::{
    CARD_H, CARD_W, COLUMN_MAX_H, COLUMN_MIN_H, COLUMN_W, EDGE, HEIGHT, MAX_W, MIN_W, TOP_GAP,
};
use crate::config::Position;
use crate::files;
use crate::geom::Rect;

pub const FILE: &str = "panel.json";
pub const SCALE_MIN: f64 = 0.8;
pub const SCALE_MAX: f64 = 2.5;
pub const STRIP_CHROME: f64 = HEIGHT - CARD_H;
pub const COLUMN_CHROME: f64 = COLUMN_W - CARD_W;
pub const STRIP_MIN_W: f64 = 640.0;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Size {
    pub w: f64,
    pub h: f64,
}

impl Size {
    pub fn new(w: f64, h: f64) -> Size {
        Size { w, h }
    }

    pub fn of(frame: &Rect) -> Size {
        Size::new(frame.w, frame.h)
    }

    fn sane(&self) -> bool {
        self.w.is_finite() && self.h.is_finite() && self.w > 0.0 && self.h > 0.0
    }
}

pub fn standard(visible: &Rect, upright: bool) -> Size {
    if upright {
        let w = COLUMN_W.min((visible.w - TOP_GAP).max(0.0));
        let room = (visible.h - 2.0 * EDGE).max(0.0);
        return Size::new(w, room.min(COLUMN_MAX_H).max(COLUMN_MIN_H.min(visible.h)));
    }
    let room = (visible.w - 2.0 * EDGE).max(0.0);
    let w = room.min(MAX_W).max(MIN_W.min(visible.w));
    Size::new(w, HEIGHT.min((visible.h - TOP_GAP).max(0.0)))
}

pub fn most(visible: &Rect, upright: bool) -> Size {
    if upright {
        let w = (COLUMN_CHROME + CARD_W * SCALE_MAX).min(visible.w - 2.0 * TOP_GAP);
        return Size::new(
            w.max(0.0).floor(),
            (visible.h - 2.0 * EDGE).max(0.0).floor(),
        );
    }
    let h = (STRIP_CHROME + CARD_H * SCALE_MAX).min(visible.h - 2.0 * TOP_GAP);
    Size::new(
        (visible.w - 2.0 * EDGE).max(0.0).floor(),
        h.max(0.0).floor(),
    )
}

pub fn least(visible: &Rect, upright: bool) -> Size {
    let most = most(visible, upright);
    if upright {
        let w = (COLUMN_CHROME + CARD_W * SCALE_MIN).round();
        return Size::new(w.min(most.w), COLUMN_MIN_H.min(most.h));
    }
    let h = (STRIP_CHROME + CARD_H * SCALE_MIN).round();
    Size::new(STRIP_MIN_W.min(most.w), h.min(most.h))
}

pub fn clamp(size: Size, visible: &Rect, upright: bool) -> Size {
    if !(size.w.is_finite() && size.h.is_finite()) {
        return standard(visible, upright);
    }
    let (least, most) = (least(visible, upright), most(visible, upright));
    Size::new(
        size.w.round().clamp(least.w, most.w),
        size.h.round().clamp(least.h, most.h),
    )
}

pub fn place(visible: &Rect, position: Position, size: Size) -> Rect {
    if position.upright() {
        let x = if position == Position::Left {
            visible.x + TOP_GAP
        } else {
            visible.right() - TOP_GAP - size.w
        };
        let y = visible.y + (visible.h - size.h) / 2.0;
        return whole(&Rect::new(x, y, size.w, size.h));
    }
    let y = if position == Position::Top {
        visible.y + TOP_GAP
    } else {
        visible.bottom() - TOP_GAP - size.h
    };
    let x = visible.x + (visible.w - size.w) / 2.0;
    whole(&Rect::new(x, y, size.w, size.h))
}

pub fn whole(frame: &Rect) -> Rect {
    Rect::new(
        frame.x.round(),
        frame.y.round(),
        frame.w.round(),
        frame.h.round(),
    )
}

pub fn frame(visible: &Rect, position: Position, saved: Option<Size>) -> Rect {
    let upright = position.upright();
    let size = match saved {
        Some(size) => clamp(size, visible, upright),
        None => standard(visible, upright),
    };
    place(visible, position, size)
}

pub fn scale(size: Size, upright: bool) -> f64 {
    let scale = if upright {
        (size.w - COLUMN_CHROME) / CARD_W
    } else {
        (size.h - STRIP_CHROME) / CARD_H
    };
    if scale.is_finite() {
        scale.clamp(SCALE_MIN, SCALE_MAX)
    } else {
        1.0
    }
}

pub fn card(scale: f64) -> (f64, f64) {
    ((CARD_W * scale).round(), (CARD_H * scale).round())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Top,
    Bottom,
    Left,
    Right,
}

impl Edge {
    pub fn of(position: Position) -> Edge {
        match position {
            Position::Top => Edge::Top,
            Position::Bottom => Edge::Bottom,
            Position::Left => Edge::Left,
            Position::Right => Edge::Right,
        }
    }

    pub fn opposite(self) -> Edge {
        match self {
            Edge::Top => Edge::Bottom,
            Edge::Bottom => Edge::Top,
            Edge::Left => Edge::Right,
            Edge::Right => Edge::Left,
        }
    }

    pub fn sideways(self) -> bool {
        matches!(self, Edge::Left | Edge::Right)
    }

    pub fn name(self) -> &'static str {
        match self {
            Edge::Top => "top",
            Edge::Bottom => "bottom",
            Edge::Left => "left",
            Edge::Right => "right",
        }
    }

    pub fn cursor(self) -> &'static str {
        if self.sideways() {
            "ew-resize"
        } else {
            "ns-resize"
        }
    }
}

pub fn edges(position: Position) -> [Edge; 3] {
    match position {
        Position::Top => [Edge::Bottom, Edge::Left, Edge::Right],
        Position::Bottom => [Edge::Top, Edge::Left, Edge::Right],
        Position::Left => [Edge::Right, Edge::Top, Edge::Bottom],
        Position::Right => [Edge::Left, Edge::Top, Edge::Bottom],
    }
}

pub fn drag(from: Size, edge: Edge, position: Position, dx: f64, dy: f64) -> Size {
    if edge == Edge::of(position) {
        return from;
    }
    let reach = if edge == Edge::of(position).opposite() {
        1.0
    } else {
        2.0
    };
    match edge {
        Edge::Top => Size::new(from.w, from.h - dy * reach),
        Edge::Bottom => Size::new(from.w, from.h + dy * reach),
        Edge::Left => Size::new(from.w - dx * reach, from.h),
        Edge::Right => Size::new(from.w + dx * reach, from.h),
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sizes {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strip: Option<Size>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column: Option<Size>,
}

impl Sizes {
    pub fn get(&self, upright: bool) -> Option<Size> {
        if upright { self.column } else { self.strip }
    }

    pub fn set(&mut self, upright: bool, size: Option<Size>) {
        let size = size.filter(Size::sane);
        if upright {
            self.column = size;
        } else {
            self.strip = size;
        }
    }

    pub fn parse(text: &str) -> Sizes {
        let read: Sizes = serde_json::from_str(text).unwrap_or_default();
        Sizes {
            strip: read.strip.filter(Size::sane),
            column: read.column.filter(Size::sane),
        }
    }

    pub fn text(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".to_owned())
    }

    pub fn load(path: &Path) -> Sizes {
        std::fs::read_to_string(path).map_or_else(|_| Sizes::default(), |text| Sizes::parse(&text))
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)
                .with_context(|| format!("cannot create {}", dir.display()))?;
        }
        files::write_atomic(path, self.text().as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::panel;

    const LAPTOP: Rect = Rect {
        x: 0.0,
        y: 25.0,
        w: 1512.0,
        h: 957.0,
    };
    const SECOND: Rect = Rect {
        x: 1512.0,
        y: -200.0,
        w: 2560.0,
        h: 1415.0,
    };

    #[test]
    fn nothing_saved_gives_the_frame_the_panel_always_had() {
        for visible in [LAPTOP, SECOND, Rect::new(0.0, 0.0, 300.0, 200.0)] {
            for position in Position::ALL {
                assert_eq!(
                    frame(&visible, position, None),
                    panel::frame(&visible, position)
                );
            }
        }
        assert_eq!(standard(&LAPTOP, false), Size::new(1320.0, HEIGHT));
        assert_eq!(standard(&LAPTOP, true), Size::new(COLUMN_W, 933.0));
        assert_eq!(scale(standard(&LAPTOP, false), false), 1.0);
        assert_eq!(scale(standard(&LAPTOP, true), true), 1.0);
    }

    #[test]
    fn a_size_is_held_between_the_smallest_panel_and_the_display() {
        assert_eq!(least(&LAPTOP, false), Size::new(640.0, 236.0));
        assert_eq!(most(&LAPTOP, false), Size::new(1488.0, 454.0));
        assert_eq!(least(&LAPTOP, true), Size::new(238.0, COLUMN_MIN_H));
        assert_eq!(most(&LAPTOP, true), Size::new(592.0, 933.0));
        assert_eq!(
            clamp(Size::new(10.0, 10.0), &LAPTOP, false),
            least(&LAPTOP, false)
        );
        assert_eq!(
            clamp(Size::new(-400.0, -2738.0), &LAPTOP, true),
            least(&LAPTOP, true)
        );
        assert_eq!(
            clamp(Size::new(9000.0, 9000.0), &LAPTOP, false),
            most(&LAPTOP, false)
        );
        assert_eq!(
            clamp(Size::new(9000.0, 10.0), &LAPTOP, true),
            Size::new(592.0, COLUMN_MIN_H)
        );
        assert_eq!(
            clamp(Size::new(900.4, 300.6), &LAPTOP, false),
            Size::new(900.0, 301.0)
        );
        assert_eq!(
            clamp(Size::new(f64::NAN, 300.0), &LAPTOP, false),
            standard(&LAPTOP, false)
        );
        let short = Rect::new(0.0, 0.0, 1280.0, 400.0);
        assert_eq!(most(&short, false), Size::new(1256.0, 384.0));
        assert_eq!(most(&short, true), Size::new(592.0, 376.0));
        let tiny = Rect::new(0.0, 0.0, 300.0, 200.0);
        for upright in [false, true] {
            let (least, most) = (least(&tiny, upright), most(&tiny, upright));
            assert!(least.w <= most.w && least.h <= most.h);
            assert_eq!(clamp(Size::new(5000.0, 5000.0), &tiny, upright), most);
        }
    }

    #[test]
    fn a_saved_size_is_cut_to_a_smaller_display() {
        let saved = Size::new(1480.0, 440.0);
        assert_eq!(
            frame(&LAPTOP, Position::Top, Some(saved)),
            Rect::new(16.0, 33.0, 1480.0, 440.0)
        );
        let small = Rect::new(0.0, 25.0, 1280.0, 400.0);
        assert_eq!(
            frame(&small, Position::Top, Some(saved)),
            Rect::new(12.0, 33.0, 1256.0, 384.0)
        );
        assert_eq!(
            frame(&small, Position::Bottom, Some(saved)),
            Rect::new(12.0, 33.0, 1256.0, 384.0)
        );
    }

    #[test]
    fn every_edge_keeps_a_resized_panel_on_its_display() {
        for visible in [LAPTOP, SECOND] {
            for position in Position::ALL {
                let upright = position.upright();
                for size in [
                    least(&visible, upright),
                    most(&visible, upright),
                    Size::new(700.0, 400.0),
                ] {
                    let f = frame(&visible, position, Some(size));
                    assert!(f.x >= visible.x && f.right() <= visible.right(), "{f:?}");
                    assert!(f.y >= visible.y && f.bottom() <= visible.bottom(), "{f:?}");
                    let centre = if upright {
                        f.y + f.h / 2.0 - (visible.y + visible.h / 2.0)
                    } else {
                        f.x + f.w / 2.0 - (visible.x + visible.w / 2.0)
                    };
                    assert!(centre.abs() <= 0.5, "{position:?} {centre}");
                    match position {
                        Position::Top => assert_eq!(f.y, visible.y + TOP_GAP),
                        Position::Bottom => assert_eq!(f.bottom(), visible.bottom() - TOP_GAP),
                        Position::Left => assert_eq!(f.x, visible.x + TOP_GAP),
                        Position::Right => assert_eq!(f.right(), visible.right() - TOP_GAP),
                    }
                }
            }
        }
    }

    #[test]
    fn a_frame_is_always_in_whole_points() {
        let odd = Rect::new(0.5, 33.25, 1470.5, 922.75);
        let third = Rect::new(-1727.0, 37.0, 1727.0, 1080.0);
        for visible in [
            LAPTOP,
            SECOND,
            odd,
            third,
            Rect::new(0.0, 0.0, 300.0, 200.0),
        ] {
            for position in Position::ALL {
                let upright = position.upright();
                let sizes = [
                    None,
                    Some(least(&visible, upright)),
                    Some(most(&visible, upright)),
                    Some(Size::new(701.0, 401.0)),
                    Some(Size::new(700.5, 400.5)),
                    Some(Size::new(333.3, 777.7)),
                ];
                for saved in sizes {
                    let f = frame(&visible, position, saved);
                    for side in [f.x, f.y, f.w, f.h] {
                        assert_eq!(side.fract(), 0.0, "{position:?} {saved:?} {f:?}");
                    }
                    assert!(f.w > 0.0 && f.h > 0.0, "{f:?}");
                    assert_eq!(place(&visible, position, Size::of(&f)), f);
                }
            }
        }
        assert_eq!(
            whole(&Rect::new(7.5, 44.4, 280.2, 899.5)),
            Rect::new(8.0, 44.0, 280.0, 900.0)
        );
        let column = frame(&Rect::new(0.0, 33.0, 1470.0, 923.0), Position::Left, None);
        assert_eq!(column, Rect::new(8.0, 45.0, 280.0, 899.0));
        let strip = frame(&Rect::new(0.0, 33.0, 1470.0, 923.0), Position::Bottom, None);
        assert_eq!(strip, Rect::new(75.0, 686.0, 1320.0, 262.0));
    }

    #[test]
    fn the_cards_follow_the_height_of_a_strip_and_the_width_of_a_column() {
        assert_eq!(card(1.0), (CARD_W, CARD_H));
        let strip = Size::new(1320.0, STRIP_CHROME + CARD_H * 1.5);
        assert_eq!(scale(strip, false), 1.5);
        assert_eq!(card(scale(strip, false)), (312.0, 192.0));
        assert_eq!(scale(Size::new(640.0, HEIGHT), false), 1.0);
        let column = Size::new(COLUMN_CHROME + CARD_W * 2.0, 700.0);
        assert_eq!(scale(column, true), 2.0);
        assert_eq!(card(scale(column, true)), (416.0, 256.0));
        assert_eq!(scale(Size::new(COLUMN_W, 400.0), true), 1.0);
        assert_eq!(scale(Size::new(1320.0, 10.0), false), SCALE_MIN);
        assert_eq!(scale(Size::new(5000.0, 700.0), true), SCALE_MAX);
        for upright in [false, true] {
            for size in [least(&LAPTOP, upright), most(&LAPTOP, upright)] {
                let (w, h) = card(scale(size, upright));
                assert!((w / h - CARD_W / CARD_H).abs() < 0.02, "{w} x {h}");
                if upright {
                    assert!(w <= size.w - 2.0 * panel::PAD);
                } else {
                    assert!(h <= size.h - STRIP_CHROME + 1.0);
                }
            }
        }
    }

    #[test]
    fn the_edges_away_from_the_screen_edge_can_be_dragged() {
        for position in Position::ALL {
            let own = Edge::of(position);
            let edges = edges(position);
            assert!(!edges.contains(&own));
            assert_eq!(edges[0], own.opposite());
            let from = Size::new(800.0, 300.0);
            assert_eq!(drag(from, own, position, 50.0, 50.0), from);
        }
        assert_eq!(Edge::Left.cursor(), "ew-resize");
        assert_eq!(Edge::Bottom.cursor(), "ns-resize");
        assert_eq!(Edge::Top.name(), "top");
    }

    #[test]
    fn a_drag_moves_the_free_edge_once_and_a_centred_edge_twice() {
        let from = Size::new(800.0, 300.0);
        let top = |edge, dx, dy| drag(from, edge, Position::Top, dx, dy);
        assert_eq!(top(Edge::Bottom, 30.0, 40.0), Size::new(800.0, 340.0));
        assert_eq!(top(Edge::Right, 30.0, 40.0), Size::new(860.0, 300.0));
        assert_eq!(top(Edge::Left, 30.0, 40.0), Size::new(740.0, 300.0));
        let bottom = |edge, dx, dy| drag(from, edge, Position::Bottom, dx, dy);
        assert_eq!(bottom(Edge::Top, 30.0, -40.0), Size::new(800.0, 340.0));
        assert_eq!(bottom(Edge::Left, -30.0, 0.0), Size::new(860.0, 300.0));
        let left = |edge, dx, dy| drag(from, edge, Position::Left, dx, dy);
        assert_eq!(left(Edge::Right, 30.0, 40.0), Size::new(830.0, 300.0));
        assert_eq!(left(Edge::Top, 30.0, -40.0), Size::new(800.0, 380.0));
        assert_eq!(left(Edge::Bottom, 30.0, -40.0), Size::new(800.0, 220.0));
        let right = |edge, dx, dy| drag(from, edge, Position::Right, dx, dy);
        assert_eq!(right(Edge::Left, -30.0, 40.0), Size::new(830.0, 300.0));
        assert_eq!(right(Edge::Bottom, 0.0, 10.0), Size::new(800.0, 320.0));
    }

    #[test]
    fn a_dragged_edge_stays_under_the_pointer() {
        for position in Position::ALL {
            let upright = position.upright();
            let saved = if upright {
                Size::new(400.0, 500.0)
            } else {
                Size::new(700.0, 400.0)
            };
            let start = frame(&LAPTOP, position, Some(saved));
            for edge in edges(position) {
                let (dx, dy) = (-24.0, 18.0);
                let size = drag(Size::of(&start), edge, position, dx, dy);
                let end = place(&LAPTOP, position, clamp(size, &LAPTOP, upright));
                let moved = match edge {
                    Edge::Top => end.y - start.y - dy,
                    Edge::Bottom => end.bottom() - start.bottom() - dy,
                    Edge::Left => end.x - start.x - dx,
                    Edge::Right => end.right() - start.right() - dx,
                };
                assert!(moved.abs() <= 0.5, "{position:?} {edge:?} {moved}");
            }
        }
    }

    #[test]
    fn each_orientation_keeps_its_own_size() {
        let mut sizes = Sizes::default();
        assert_eq!((sizes.get(false), sizes.get(true)), (None, None));
        sizes.set(false, Some(Size::new(900.0, 300.0)));
        assert_eq!(sizes.get(false), Some(Size::new(900.0, 300.0)));
        assert_eq!(sizes.get(true), None);
        sizes.set(true, Some(Size::new(320.0, 800.0)));
        assert_eq!(sizes.get(false), Some(Size::new(900.0, 300.0)));
        assert_eq!(sizes.get(true), Some(Size::new(320.0, 800.0)));
        sizes.set(false, None);
        assert_eq!(sizes.get(false), None);
        assert_eq!(sizes.get(true), Some(Size::new(320.0, 800.0)));
        sizes.set(true, Some(Size::new(f64::INFINITY, 800.0)));
        assert_eq!(sizes.get(true), None);
    }

    #[test]
    fn sizes_survive_the_file_and_a_broken_file_means_the_defaults() {
        let mut sizes = Sizes::default();
        assert_eq!(Sizes::parse(&sizes.text()), sizes);
        sizes.set(false, Some(Size::new(900.0, 300.0)));
        assert_eq!(Sizes::parse(&sizes.text()), sizes);
        assert!(!sizes.text().contains("column"));
        sizes.set(true, Some(Size::new(320.0, 800.0)));
        assert_eq!(Sizes::parse(&sizes.text()), sizes);
        for broken in ["", "nonsense", "[]", "{\"strip\": 4}"] {
            assert_eq!(Sizes::parse(broken), Sizes::default(), "{broken}");
        }
        let odd = "{\"strip\": {\"w\": -5, \"h\": 300}, \"column\": {\"w\": 300, \"h\": 700}, \"more\": 1}";
        let read = Sizes::parse(odd);
        assert_eq!(read.strip, None);
        assert_eq!(read.column, Some(Size::new(300.0, 700.0)));

        let dir = std::env::temp_dir().join(format!("screepy-resize-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("history").join(FILE);
        assert_eq!(Sizes::load(&path), Sizes::default());
        sizes.save(&path).unwrap();
        assert_eq!(Sizes::load(&path), sizes);
        sizes.set(false, None);
        sizes.save(&path).unwrap();
        assert_eq!(Sizes::load(&path), sizes);
        std::fs::write(&path, b"{").unwrap();
        assert_eq!(Sizes::load(&path), Sizes::default());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
