use super::OutputInfo;
use crate::geom::{Point, Rect};

#[derive(Clone, Debug, PartialEq)]
pub struct WindowInfo {
    pub id: u32,
    pub pid: i32,
    pub layer: i64,
    pub alpha: f64,
    pub bounds: Rect,
}

pub const MIN_WINDOW: f64 = 24.0;

pub fn window_rects(windows: &[WindowInfo], own_pid: i32, desktop: &Rect) -> Vec<Rect> {
    let view = Rect::new(0.0, 0.0, desktop.w, desktop.h);
    windows
        .iter()
        .filter(|w| w.layer == 0 && w.pid != own_pid && w.alpha > 0.0)
        .map(|w| w.bounds.translate(-desktop.x, -desktop.y).clamp_to(&view))
        .filter(|r| r.w >= MIN_WINDOW && r.h >= MIN_WINDOW)
        .collect()
}

pub fn output_rect(o: &OutputInfo) -> Rect {
    Rect::new(o.x, o.y, o.width, o.height)
}

pub fn output_at(outputs: &[OutputInfo], p: Point) -> Option<usize> {
    outputs.iter().position(|o| output_rect(o).contains(p))
}

pub fn focused(outputs: &[OutputInfo], pointer: Option<Point>) -> usize {
    pointer.and_then(|p| output_at(outputs, p)).unwrap_or(0)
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

    fn win(id: u32, pid: i32, layer: i64, alpha: f64, b: Rect) -> WindowInfo {
        WindowInfo {
            id,
            pid,
            layer,
            alpha,
            bounds: b,
        }
    }

    #[test]
    fn windows_keep_their_order_and_move_into_the_desktop() {
        let desktop = Rect::new(-1920.0, 0.0, 3390.0, 1080.0);
        let windows = [
            win(1, 10, 0, 1.0, Rect::new(100.0, 100.0, 800.0, 600.0)),
            win(2, 10, 25, 1.0, Rect::new(0.0, 0.0, 1470.0, 33.0)),
            win(3, 77, 0, 1.0, Rect::new(0.0, 0.0, 1470.0, 956.0)),
            win(4, 11, 0, 0.0, Rect::new(0.0, 0.0, 500.0, 500.0)),
            win(5, 12, 0, 1.0, Rect::new(-1900.0, 50.0, 400.0, 300.0)),
            win(6, 12, 0, 1.0, Rect::new(10.0, 10.0, 8.0, 8.0)),
            win(7, 12, 0, 1.0, Rect::new(1400.0, 900.0, 500.0, 500.0)),
        ];
        assert_eq!(
            window_rects(&windows, 77, &desktop),
            [
                Rect::new(2020.0, 100.0, 800.0, 600.0),
                Rect::new(20.0, 50.0, 400.0, 300.0),
                Rect::new(3320.0, 900.0, 70.0, 180.0),
            ]
        );
    }

    #[test]
    fn the_focused_output_holds_the_pointer() {
        let outs = [
            out("1", 0.0, 0.0, 1470.0, 956.0),
            out("2", -1920.0, -124.0, 1920.0, 1080.0),
        ];
        assert_eq!(focused(&outs, Some(Point::new(10.0, 10.0))), 0);
        assert_eq!(focused(&outs, Some(Point::new(-5.0, 0.0))), 1);
        assert_eq!(focused(&outs, Some(Point::new(9000.0, 0.0))), 0);
        assert_eq!(focused(&outs, None), 0);
        assert_eq!(output_at(&outs, Point::new(-1920.0, -124.0)), Some(1));
        assert_eq!(output_at(&outs, Point::new(0.0, -1.0)), None);
    }
}
