pub type Ease = fn(f64) -> f64;

pub fn out_cubic(t: f64) -> f64 {
    1.0 - (1.0 - t).powi(3)
}

pub fn in_cubic(t: f64) -> f64 {
    t.powi(3)
}

pub fn out_quad(t: f64) -> f64 {
    1.0 - (1.0 - t).powi(2)
}

pub fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn easings_hit_ends() {
        for e in [out_cubic as Ease, in_cubic, out_quad] {
            assert!(e(0.0).abs() < 1e-9);
            assert!((e(1.0) - 1.0).abs() < 1e-9);
        }
        assert!(out_cubic(0.5) > 0.5);
        assert!(in_cubic(0.5) < 0.5);
        assert_eq!(lerp(2.0, 4.0, 0.5), 3.0);
    }
}
