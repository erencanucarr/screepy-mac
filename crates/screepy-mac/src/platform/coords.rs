use screepy_core::geom::{Point, Rect};

pub fn flip_rect(primary_height: f64, r: Rect) -> Rect {
    Rect::new(r.x, primary_height - r.y - r.h, r.w, r.h)
}

pub fn flip_point(primary_height: f64, p: Point) -> Point {
    Point::new(p.x, primary_height - p.y)
}

pub fn fills(bounds: &Rect, frame: &Rect) -> bool {
    let near = |a: f64, b: f64| (a - b).abs() < 0.01;
    near(frame.x, bounds.x)
        && near(frame.y, bounds.y)
        && near(frame.right(), bounds.right())
        && near(frame.bottom(), bounds.bottom())
}

pub fn pixels(points: f64, scale: f64) -> u32 {
    (points * scale).round().max(0.0) as u32
}

pub fn same_layout(a: &[(u32, Rect)], b: &[(u32, Rect)]) -> bool {
    let sorted = |l: &[(u32, Rect)]| {
        let mut l = l.to_vec();
        l.sort_unstable_by_key(|(id, _)| *id);
        l
    };
    let (a, b) = (sorted(a), sorted(b));
    a.len() == b.len()
        && a.iter()
            .zip(&b)
            .all(|((ia, ra), (ib, rb))| ia == ib && fills(ra, rb))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flipping_is_its_own_inverse() {
        let r = Rect::new(-1920.0, 200.0, 800.0, 600.0);
        let cg = flip_rect(1080.0, r);
        assert_eq!(cg, Rect::new(-1920.0, 280.0, 800.0, 600.0));
        assert_eq!(flip_rect(1080.0, cg), r);
        let p = Point::new(10.0, 1100.0);
        assert_eq!(flip_point(1080.0, p), Point::new(10.0, -20.0));
        assert_eq!(flip_point(1080.0, flip_point(1080.0, p)), p);
    }

    #[test]
    fn a_view_fills_its_window_only_edge_to_edge() {
        let bounds = Rect::new(0.0, 0.0, 1320.0, 262.0);
        assert!(fills(&bounds, &bounds));
        assert!(fills(&bounds, &Rect::new(0.0, 0.0, 1320.0, 262.004)));
        for short in [
            Rect::new(0.0, 0.0, 1320.0, 261.0),
            Rect::new(0.0, 1.0, 1320.0, 261.0),
            Rect::new(0.0, 0.0, 1319.0, 262.0),
            Rect::new(1.0, 0.0, 1319.0, 262.0),
            Rect::new(0.0, -0.5, 1320.0, 262.0),
            Rect::new(0.0, 0.0, 1320.0, 262.5),
        ] {
            assert!(!fills(&bounds, &short), "{short:?}");
        }
    }

    #[test]
    fn a_display_list_is_the_same_only_with_the_same_frames() {
        let mac = (1, Rect::new(0.0, 0.0, 1470.0, 956.0));
        let qhd = (2, Rect::new(-549.0, -1440.0, 2560.0, 1440.0));
        assert!(same_layout(&[mac, qhd], &[qhd, mac]));
        assert!(same_layout(
            &[mac, qhd],
            &[mac, (2, Rect::new(-549.0, -1440.0, 2560.0, 1440.004))]
        ));
        for other in [
            vec![mac],
            vec![mac, qhd, (3, Rect::new(1470.0, 0.0, 1920.0, 1080.0))],
            vec![mac, (2, Rect::new(-549.0, -1080.0, 1920.0, 1080.0))],
            vec![mac, (2, Rect::new(0.0, -1440.0, 2560.0, 1440.0))],
            vec![mac, (3, Rect::new(-549.0, -1440.0, 2560.0, 1440.0))],
        ] {
            assert!(!same_layout(&[mac, qhd], &other), "{other:?}");
        }
    }

    #[test]
    fn pixels_round_fractional_scales() {
        assert_eq!(pixels(1512.0, 2.0), 3024);
        assert_eq!(pixels(1280.0, 1.5), 1920);
        assert_eq!(pixels(333.0, 1.25), 416);
        assert_eq!(pixels(-4.0, 2.0), 0);
    }
}
