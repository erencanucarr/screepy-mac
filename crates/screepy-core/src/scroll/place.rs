use crate::geom::{Point, Rect};

pub const GAP: f64 = 12.0;
const EDGE: f64 = 8.0;

#[derive(Clone, Debug, PartialEq)]
pub enum Spot {
    Beside(Point),
    Other { index: usize, at: Point },
    Inside { at: Point, area: Rect },
}

impl Spot {
    pub fn outside(&self) -> bool {
        !matches!(self, Spot::Inside { .. })
    }
}

pub fn beside(screen: (f64, f64), a: &Rect, bar: (f64, f64)) -> Option<Point> {
    let (w, h) = screen;
    let (bw, bh) = bar;
    let top = a.y.min(h - bh - EDGE).max(EDGE);
    let right = (a.right() - bw).max(EDGE);
    let spots = [
        (
            a.right() + GAP + bw <= w - EDGE,
            Point::new(a.right() + GAP, top),
        ),
        (a.x - GAP - bw >= EDGE, Point::new(a.x - GAP - bw, top)),
        (
            a.bottom() + GAP + bh <= h - EDGE,
            Point::new(right, a.bottom() + GAP),
        ),
        (a.y - GAP - bh >= EDGE, Point::new(right, a.y - GAP - bh)),
    ];
    spots.into_iter().find(|s| s.0).map(|s| s.1)
}

pub fn place(screen: (f64, f64), a: &Rect, bar: (f64, f64), others: &[(f64, f64)]) -> Spot {
    if let Some(p) = beside(screen, a, bar) {
        return Spot::Beside(p);
    }
    let (bw, bh) = bar;
    if let Some((index, (ow, oh))) = others.iter().enumerate().next() {
        return Spot::Other {
            index,
            at: Point::new(((ow - bw) / 2.0).round(), ((oh - bh) / 2.0).round()),
        };
    }
    let strip = bw + GAP * 2.0;
    let area = Rect::new(a.x, a.y, (a.w - strip).max(1.0), a.h);
    let y = (a.y + (a.h - bh) / 2.0).min(screen.1 - bh - EDGE).max(EDGE);
    Spot::Inside {
        at: Point::new(a.right() - strip + GAP, y),
        area,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: (f64, f64) = (1920.0, 1080.0);
    const BAR: (f64, f64) = (38.0, 170.0);

    #[test]
    fn prefers_the_right_side() {
        let a = Rect::new(100.0, 200.0, 800.0, 600.0);
        assert_eq!(
            place(SCREEN, &a, BAR, &[]),
            Spot::Beside(Point::new(912.0, 200.0))
        );
    }

    #[test]
    fn falls_back_left_then_below_then_above() {
        let right = Rect::new(400.0, 1000.0, 1500.0, 70.0);
        assert_eq!(beside(SCREEN, &right, BAR), Some(Point::new(350.0, 902.0)));
        let wide = Rect::new(20.0, 100.0, 1880.0, 500.0);
        assert_eq!(beside(SCREEN, &wide, BAR), Some(Point::new(1862.0, 612.0)));
        let low = Rect::new(20.0, 500.0, 1880.0, 560.0);
        assert_eq!(beside(SCREEN, &low, BAR), Some(Point::new(1862.0, 318.0)));
    }

    #[test]
    fn full_screen_uses_another_monitor() {
        let a = Rect::new(0.0, 0.0, 1920.0, 1080.0);
        assert_eq!(
            place(SCREEN, &a, BAR, &[(2560.0, 1440.0)]),
            Spot::Other {
                index: 0,
                at: Point::new(1261.0, 635.0)
            }
        );
    }

    #[test]
    fn single_full_screen_narrows_the_region() {
        let a = Rect::new(0.0, 0.0, 1920.0, 1080.0);
        let s = place(SCREEN, &a, BAR, &[]);
        assert!(!s.outside());
        assert_eq!(
            s,
            Spot::Inside {
                at: Point::new(1870.0, 455.0),
                area: Rect::new(0.0, 0.0, 1858.0, 1080.0)
            }
        );
    }
}
