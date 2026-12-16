use ttf_parser::{Face, GlyphId, OutlineBuilder};

use super::draw::Seg;
use crate::geom::Point;

struct Pen<'a> {
    out: &'a mut Vec<Seg>,
    x: f64,
    y: f64,
    k: f64,
}

impl Pen<'_> {
    fn at(&self, x: f32, y: f32) -> Point {
        Point::new(
            self.x + f64::from(x) * self.k,
            self.y - f64::from(y) * self.k,
        )
    }
}

impl OutlineBuilder for Pen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.out.push(Seg::Move(self.at(x, y)));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.out.push(Seg::Line(self.at(x, y)));
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.out.push(Seg::Quad(self.at(x1, y1), self.at(x, y)));
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.out
            .push(Seg::Cubic(self.at(x1, y1), self.at(x2, y2), self.at(x, y)));
    }

    fn close(&mut self) {
        self.out.push(Seg::Close);
    }
}

fn glyph(face: &Face, c: char) -> GlyphId {
    face.glyph_index(c).unwrap_or(GlyphId(0))
}

fn factor(face: &Face, size: f64) -> f64 {
    size / f64::from(face.units_per_em().max(1))
}

pub fn measure(font: &[u8], text: &str, size: f64) -> (f64, f64) {
    let Ok(face) = Face::parse(font, 0) else {
        return (0.0, 0.0);
    };
    let k = factor(&face, size);
    let width: f64 = text
        .chars()
        .map(|c| f64::from(face.glyph_hor_advance(glyph(&face, c)).unwrap_or(0)))
        .sum();
    let height =
        f64::from(face.ascender()) - f64::from(face.descender()) + f64::from(face.line_gap());
    (width * k, height * k)
}

pub fn outline(font: &[u8], text: &str, size: f64, at: Point) -> Vec<Seg> {
    let mut out = Vec::new();
    let Ok(face) = Face::parse(font, 0) else {
        return out;
    };
    let k = factor(&face, size);
    let baseline = at.y + (f64::from(face.ascender()) + f64::from(face.line_gap()) / 2.0) * k;
    let mut x = at.x;
    for c in text.chars() {
        let id = glyph(&face, c);
        let mut pen = Pen {
            out: &mut out,
            x,
            y: baseline,
            k,
        };
        face.outline_glyph(id, &mut pen);
        x += f64::from(face.glyph_hor_advance(id).unwrap_or(0)) * k;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const FONT: &[u8] = include_bytes!("../../../../assets/fonts/Inter-SemiBold.ttf");

    #[test]
    fn width_grows_with_the_text_and_height_with_the_size() {
        let (w1, h1) = measure(FONT, "Ag", 21.0);
        let (w2, h2) = measure(FONT, "AgAg", 21.0);
        assert!(w1 > 10.0 && (w2 - 2.0 * w1).abs() < 1e-6);
        assert!((h1 - h2).abs() < 1e-9);
        assert!(h1 > 21.0 && h1 < 21.0 * 1.5);
        let (w3, h3) = measure(FONT, "Ag", 42.0);
        assert!((w3 - 2.0 * w1).abs() < 1e-6 && (h3 - 2.0 * h1).abs() < 1e-6);
        assert_eq!(measure(FONT, "", 21.0).0, 0.0);
        assert_eq!(measure(b"not a font", "Ag", 21.0), (0.0, 0.0));
    }

    #[test]
    fn outlines_stay_inside_the_measured_box() {
        let at = Point::new(100.0, 50.0);
        let (w, h) = measure(FONT, "Şğıİöüç", 30.0);
        let path = outline(FONT, "Şğıİöüç", 30.0, at);
        assert!(path.len() > 50);
        assert!(matches!(path[0], Seg::Move(_)));
        for seg in &path {
            let points: Vec<Point> = match *seg {
                Seg::Move(p) | Seg::Line(p) => vec![p],
                Seg::Quad(a, b) => vec![a, b],
                Seg::Cubic(a, b, c) => vec![a, b, c],
                Seg::Close => Vec::new(),
            };
            for p in points {
                assert!(p.x >= at.x - 3.0 && p.x <= at.x + w + 3.0, "{p:?}");
                assert!(p.y >= at.y - 3.0 && p.y <= at.y + h + 3.0, "{p:?}");
            }
        }
        assert!(outline(b"not a font", "a", 30.0, at).is_empty());
    }

    #[test]
    fn turkish_letters_have_their_own_glyphs() {
        let face = Face::parse(FONT, 0).unwrap();
        for c in "şŞğĞıİöÖüÜçÇ".chars() {
            assert!(face.glyph_index(c).is_some(), "{c}");
        }
    }
}
