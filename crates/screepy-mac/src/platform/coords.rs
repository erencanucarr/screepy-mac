use screepy_core::geom::{Point, Rect};

pub fn flip_rect(primary_height: f64, r: Rect) -> Rect {
    Rect::new(r.x, primary_height - r.y - r.h, r.w, r.h)
}

pub fn flip_point(primary_height: f64, p: Point) -> Point {
    Point::new(p.x, primary_height - p.y)
}

pub fn pixels(points: f64, scale: f64) -> u32 {
    (points * scale).round().max(0.0) as u32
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
    fn pixels_round_fractional_scales() {
        assert_eq!(pixels(1512.0, 2.0), 3024);
        assert_eq!(pixels(1280.0, 1.5), 1920);
        assert_eq!(pixels(333.0, 1.25), 416);
        assert_eq!(pixels(-4.0, 2.0), 0);
    }
}
