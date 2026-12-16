use crate::geom::Rect;

pub const MIN_SCALE: f64 = 0.1;
pub const MAX_SCALE: f64 = 6.0;
pub const MIN_OPACITY: f64 = 0.15;
pub const KEEP_VISIBLE: f64 = 40.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub x: f64,
    pub y: f64,
    pub s: f64,
}

pub fn place(area: Option<Rect>, bw: f64, bh: f64, sw: f64, sh: f64) -> Placement {
    if let Some(a) = area
        && a.w > 2.0
        && (a.w < sw * 0.9 || a.h < sh * 0.9)
    {
        return Placement {
            x: a.x,
            y: a.y,
            s: a.w / bw,
        };
    }
    let s = (sw * 0.6 / bw).min(sh * 0.6 / bh).min(1.0);
    Placement {
        x: ((sw - bw * s) / 2.0).round(),
        y: ((sh - bh * s) / 2.0).round(),
        s,
    }
}

pub fn zoom(p: Placement, factor: f64, mx: f64, my: f64) -> Placement {
    let n = (p.s * factor).clamp(MIN_SCALE, MAX_SCALE);
    let k = n / p.s;
    Placement {
        x: p.x + mx - mx * k,
        y: p.y + my - my * k,
        s: n,
    }
}

pub fn fade(op: f64, delta: f64) -> f64 {
    (((op + delta) * 100.0).round() / 100.0).clamp(MIN_OPACITY, 1.0)
}

pub fn clamp_drag(x: f64, y: f64, w: f64, h: f64, sw: f64, sh: f64) -> (f64, f64) {
    let cx = x.max(KEEP_VISIBLE - w).min(sw - KEEP_VISIBLE);
    let cy = y.max(KEEP_VISIBLE - h).min(sh - KEEP_VISIBLE);
    (cx, cy)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captured_area_keeps_its_spot() {
        let p = place(
            Some(Rect::new(100.0, 50.0, 400.0, 300.0)),
            800.0,
            600.0,
            1920.0,
            1080.0,
        );
        assert_eq!(
            p,
            Placement {
                x: 100.0,
                y: 50.0,
                s: 0.5
            }
        );
    }

    #[test]
    fn cli_pins_centre_at_sixty_percent() {
        let p = place(None, 3840.0, 2160.0, 1920.0, 1080.0);
        assert!((p.s - 0.3).abs() < 1e-9);
        assert_eq!((p.x, p.y), (384.0, 216.0));
        let small = place(None, 200.0, 100.0, 1920.0, 1080.0);
        assert_eq!(small.s, 1.0);
        assert_eq!((small.x, small.y), (860.0, 490.0));
    }

    #[test]
    fn full_screen_area_is_centred() {
        let p = place(
            Some(Rect::new(0.0, 0.0, 1920.0, 1080.0)),
            1920.0,
            1080.0,
            1920.0,
            1080.0,
        );
        assert!((p.s - 0.6).abs() < 1e-9);
    }

    #[test]
    fn zoom_keeps_cursor_point() {
        let p = Placement {
            x: 100.0,
            y: 100.0,
            s: 1.0,
        };
        let z = zoom(p, 2.0, 50.0, 20.0);
        assert_eq!(
            z,
            Placement {
                x: 50.0,
                y: 80.0,
                s: 2.0
            }
        );
        assert_eq!(zoom(z, 100.0, 0.0, 0.0).s, MAX_SCALE);
        assert_eq!(zoom(p, 0.001, 0.0, 0.0).s, MIN_SCALE);
    }

    #[test]
    fn fade_rounds_and_clamps() {
        assert_eq!(fade(1.0, 0.1), 1.0);
        assert_eq!(fade(0.2, -0.1), MIN_OPACITY);
        assert_eq!(fade(0.5, -0.1), 0.4);
        assert_eq!(fade(0.5, 0.05), 0.55);
    }

    #[test]
    fn drag_keeps_a_corner_on_screen() {
        assert_eq!(
            clamp_drag(-500.0, 2000.0, 200.0, 100.0, 1920.0, 1080.0),
            (-160.0, 1040.0)
        );
        assert_eq!(
            clamp_drag(10.0, 10.0, 200.0, 100.0, 1920.0, 1080.0),
            (10.0, 10.0)
        );
    }
}
