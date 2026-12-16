use super::mark::Tool;
use crate::geom::Rect;
use crate::theme::{Color, Metrics};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Full,
    Compact,
    Stacked,
}

pub const STEPPER_VALUE: f64 = 44.0;
pub const ROW_GAP: f64 = 6.0;

pub fn stepper_width(btn: f64, gap: f64) -> f64 {
    2.0 * (btn - 10.0) + STEPPER_VALUE + 2.0 * gap
}

pub fn size_text(size: f64) -> String {
    if (size - size.round()).abs() < 0.05 {
        format!("{size:.0} px")
    } else {
        format!("{size:.1} px")
    }
}

struct Widths {
    tools: f64,
    inks: f64,
    sizes: f64,
    rest: f64,
    sep: f64,
    swatch: f64,
    pad: f64,
}

fn widths(m: &Metrics, inks: usize) -> Widths {
    let tools = Tool::ALL.len() as f64;
    let inks = inks as f64;
    let sep = m.group_gap * 2.0 + 1.0;
    Widths {
        tools: tools * m.btn + (tools - 1.0) * m.gap,
        inks: (inks + 1.0) * (m.swatch + 10.0) + inks * m.gap,
        sizes: 3.0 * (m.btn - 4.0) + 3.0 * m.gap + stepper_width(m.btn, m.gap),
        rest: 8.0 * m.btn + 5.0 * m.gap + 2.0 * sep,
        sep,
        swatch: m.swatch + 10.0,
        pad: m.bar_pad * 2.0,
    }
}

pub fn layout_for(room: f64, m: &Metrics, inks: usize) -> Layout {
    let w = widths(m, inks);
    let full = w.tools + w.inks + w.sizes + w.rest + 3.0 * w.sep + w.pad;
    let tight = w.tools + w.swatch + w.rest + 2.0 * w.sep + w.pad;
    if full <= room {
        Layout::Full
    } else if tight <= room {
        Layout::Compact
    } else {
        Layout::Stacked
    }
}

pub fn size(layout: Layout, m: &Metrics, inks: usize) -> (f64, f64) {
    let w = widths(m, inks);
    let row = m.btn + w.pad + 2.0;
    match layout {
        Layout::Full => (
            w.tools + w.inks + w.sizes + w.rest + 3.0 * w.sep + w.pad + 2.0,
            row,
        ),
        Layout::Compact => (w.tools + w.swatch + w.rest + 2.0 * w.sep + w.pad + 2.0, row),
        Layout::Stacked => (
            (w.tools + w.pad + 2.0).max(w.swatch + w.rest + w.sep + w.pad + 2.0),
            row * 2.0 + ROW_GAP,
        ),
    }
}

pub fn pop_size(m: &Metrics, inks: usize) -> (f64, f64) {
    let w = widths(m, inks);
    (w.inks + w.sizes + w.sep + w.pad + 2.0, m.btn + w.pad + 2.0)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub x: f64,
    pub y: f64,
    pub under: bool,
}

pub fn place(area: &Rect, bw: f64, bh: f64, vw: f64, vh: f64) -> Placement {
    let below = area.bottom() + 10.0;
    let above = area.y - bh - 10.0;
    let under = below + bh <= vh - 8.0;
    let x = (area.right() - bw).min(vw - bw - 8.0).max(8.0);
    let y = if under {
        below
    } else if above >= 8.0 {
        above
    } else {
        (area.bottom() - bh - 10.0).min(vh - bh - 8.0).max(8.0)
    };
    Placement { x, y, under }
}

pub fn place_pop(
    anchor_x: f64,
    bar: &Placement,
    bar_h: f64,
    pop: (f64, f64),
    vw: f64,
    vh: f64,
) -> (f64, f64) {
    let x = (anchor_x - pop.0 / 2.0).min(vw - pop.0 - 8.0).max(8.0);
    let y = if bar.under {
        bar.y + bar_h + 8.0
    } else {
        bar.y - pop.1 - 8.0
    };
    (x, y.clamp(0.0, (vh - pop.1).max(0.0)))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cmd {
    Tool(Tool),
    Ink(usize),
    Pick,
    Size(usize),
    Grow(i32),
    Pop(usize),
    Undo,
    Redo,
    Ocr,
    Pin,
    Save,
    Copy,
    Cancel,
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub tool: Tool,
    pub ink: usize,
    pub colour: Color,
    pub custom: Color,
    pub picking: bool,
    pub size: f64,
    pub can_undo: bool,
    pub can_redo: bool,
    pub ocr: bool,
    pub popped: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_collapses_with_room() {
        let m = Metrics::default();
        assert_eq!(layout_for(2000.0, &m, 7), Layout::Full);
        assert_eq!(layout_for(690.0, &m, 7), Layout::Compact);
        assert_eq!(layout_for(400.0, &m, 7), Layout::Stacked);
    }

    #[test]
    fn each_layout_fits_the_room_it_was_chosen_for() {
        let m = Metrics::default();
        for room in [2000.0, 1100.0, 900.0, 690.0, 640.0] {
            let layout = layout_for(room, &m, 7);
            if layout != Layout::Stacked {
                assert!(size(layout, &m, 7).0 <= room + 2.0, "{layout:?} in {room}");
            }
        }
        let (full, row) = size(Layout::Full, &m, 7);
        let (tight, _) = size(Layout::Compact, &m, 7);
        let (stacked, tall) = size(Layout::Stacked, &m, 7);
        assert!(full > tight && tight > stacked);
        assert_eq!(tall, row * 2.0 + ROW_GAP);
        assert!(pop_size(&m, 7).0 < full);
    }

    #[test]
    fn bar_goes_below_then_above_then_inside() {
        let a = Rect::new(100.0, 100.0, 400.0, 200.0);
        let p = place(&a, 300.0, 40.0, 1920.0, 1080.0);
        assert_eq!(
            p,
            Placement {
                x: 200.0,
                y: 310.0,
                under: true
            }
        );
        let low = Rect::new(100.0, 600.0, 400.0, 470.0);
        let p = place(&low, 300.0, 40.0, 1920.0, 1080.0);
        assert!(!p.under);
        assert_eq!(p.y, 550.0);
        let full = Rect::new(0.0, 0.0, 1920.0, 1080.0);
        let p = place(&full, 300.0, 40.0, 1920.0, 1080.0);
        assert_eq!(p.y, 1030.0);
        assert_eq!(p.x, 1612.0);
        let left = Rect::new(0.0, 0.0, 50.0, 50.0);
        assert_eq!(place(&left, 300.0, 40.0, 1920.0, 1080.0).x, 8.0);
    }

    #[test]
    fn the_popover_sits_on_the_free_side_of_the_bar() {
        let under = Placement {
            x: 200.0,
            y: 310.0,
            under: true,
        };
        assert_eq!(
            place_pop(400.0, &under, 40.0, (300.0, 40.0), 1920.0, 1080.0),
            (250.0, 358.0)
        );
        let above = Placement {
            x: 200.0,
            y: 550.0,
            under: false,
        };
        assert_eq!(
            place_pop(20.0, &above, 40.0, (300.0, 40.0), 1920.0, 1080.0),
            (8.0, 502.0)
        );
    }

    #[test]
    fn sizes_read_as_whole_pixels_when_they_are() {
        assert_eq!(size_text(13.0), "13 px");
        assert_eq!(size_text(3.5), "3.5 px");
        assert_eq!(size_text(64.0), "64 px");
    }
}
