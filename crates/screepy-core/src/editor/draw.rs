use super::mark::{Mark, Shape, Tool, pale};
use super::text;
use crate::geom::{Point, Rect};
use crate::theme::Color;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seg {
    Move(Point),
    Line(Point),
    Quad(Point, Point),
    Cubic(Point, Point, Point),
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cap {
    Butt,
    Round,
    Square,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Join {
    Miter,
    Round,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Paint {
    Fill { even_odd: bool },
    Stroke { width: f64, cap: Cap, join: Join },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub path: Vec<Seg>,
    pub paint: Paint,
    pub color: Color,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Prim {
    Shape(Item),
    Blocks { rect: Rect, px: f64 },
    Solid { rect: Rect, color: Color },
}

#[derive(Clone, Copy)]
pub struct Fonts {
    pub text: &'static [u8],
    pub digits: &'static [u8],
}

impl std::fmt::Debug for Fonts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Fonts({}, {})", self.text.len(), self.digits.len())
    }
}

pub const HIGHLIGHT: f32 = 0.42;
pub const TEXT_EDGE: f64 = 2.0;

// ---- paths

const KAPPA: f64 = 0.552_284_749_830_793_6;

pub fn polyline(points: &[Point]) -> Vec<Seg> {
    let mut path = Vec::with_capacity(points.len() + 1);
    if let Some(first) = points.first() {
        path.push(Seg::Move(*first));
        if points.len() == 1 {
            path.push(Seg::Line(*first));
        }
        path.extend(points[1..].iter().map(|p| Seg::Line(*p)));
    }
    path
}

pub fn ellipse(r: &Rect) -> Vec<Seg> {
    let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
    let (rx, ry) = (r.w / 2.0, r.h / 2.0);
    let (kx, ky) = (rx * KAPPA, ry * KAPPA);
    let p = Point::new;
    vec![
        Seg::Move(p(cx + rx, cy)),
        Seg::Cubic(p(cx + rx, cy + ky), p(cx + kx, cy + ry), p(cx, cy + ry)),
        Seg::Cubic(p(cx - kx, cy + ry), p(cx - rx, cy + ky), p(cx - rx, cy)),
        Seg::Cubic(p(cx - rx, cy - ky), p(cx - kx, cy - ry), p(cx, cy - ry)),
        Seg::Cubic(p(cx + kx, cy - ry), p(cx + rx, cy - ky), p(cx + rx, cy)),
        Seg::Close,
    ]
}

pub fn rounded(r: &Rect, radius: f64) -> Vec<Seg> {
    let q = radius.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    let p = Point::new;
    let (x1, y1, x2, y2) = (r.x, r.y, r.right(), r.bottom());
    if q <= 0.0 {
        return vec![
            Seg::Move(p(x1, y1)),
            Seg::Line(p(x2, y1)),
            Seg::Line(p(x2, y2)),
            Seg::Line(p(x1, y2)),
            Seg::Close,
        ];
    }
    let k = q * (1.0 - KAPPA);
    vec![
        Seg::Move(p(x1 + q, y1)),
        Seg::Line(p(x2 - q, y1)),
        Seg::Cubic(p(x2 - k, y1), p(x2, y1 + k), p(x2, y1 + q)),
        Seg::Line(p(x2, y2 - q)),
        Seg::Cubic(p(x2, y2 - k), p(x2 - k, y2), p(x2 - q, y2)),
        Seg::Line(p(x1 + q, y2)),
        Seg::Cubic(p(x1 + k, y2), p(x1, y2 - k), p(x1, y2 - q)),
        Seg::Line(p(x1, y1 + q)),
        Seg::Cubic(p(x1, y1 + k), p(x1 + k, y1), p(x1 + q, y1)),
        Seg::Close,
    ]
}

pub fn border(r: &Rect, radius: f64, width: f64) -> Vec<Seg> {
    let mut path = rounded(r, radius);
    let inner = Rect::new(
        r.x + width,
        r.y + width,
        (r.w - width * 2.0).max(0.0),
        (r.h - width * 2.0).max(0.0),
    );
    if inner.w > 0.0 && inner.h > 0.0 {
        path.extend(rounded(&inner, (radius - width).max(0.0)));
    }
    path
}

fn fill(path: Vec<Seg>, color: Color) -> Prim {
    Prim::Shape(Item {
        path,
        paint: Paint::Fill { even_odd: false },
        color,
    })
}

fn ring(path: Vec<Seg>, color: Color) -> Prim {
    Prim::Shape(Item {
        path,
        paint: Paint::Fill { even_odd: true },
        color,
    })
}

fn stroke(path: Vec<Seg>, width: f64, cap: Cap, join: Join, color: Color) -> Prim {
    Prim::Shape(Item {
        path,
        paint: Paint::Stroke { width, cap, join },
        color,
    })
}

// ---- marks

fn arrow(a: Point, b: Point, w: f64, c: Color) -> Vec<Prim> {
    let ang = (b.y - a.y).atan2(b.x - a.x);
    let hl = w * 3.2 + 7.0;
    let back = (hl * 0.8).min((b.x - a.x).hypot(b.y - a.y));
    let base = Point::new(b.x - ang.cos() * back, b.y - ang.sin() * back);
    let l = Point::new(b.x - (ang - 0.42).cos() * hl, b.y - (ang - 0.42).sin() * hl);
    let r = Point::new(b.x - (ang + 0.42).cos() * hl, b.y - (ang + 0.42).sin() * hl);
    let head = vec![Seg::Move(b), Seg::Line(l), Seg::Line(r), Seg::Close];
    vec![
        stroke(polyline(&[a, base]), w, Cap::Round, Join::Round, c),
        fill(head.clone(), c),
        stroke(head, 1.0, Cap::Round, Join::Round, c),
    ]
}

pub fn prims(m: &Mark, inks: &[Color], fonts: &Fonts) -> Vec<Prim> {
    let c = m.color;
    let ink = |i: usize| inks.get(i).copied().unwrap_or(c);
    match (&m.shape, m.tool) {
        (Shape::Path(pts), Tool::Highlighter) => vec![stroke(
            polyline(pts),
            m.width,
            Cap::Square,
            Join::Round,
            c.with_alpha(c.a * HIGHLIGHT),
        )],
        (Shape::Path(pts), _) => {
            vec![stroke(polyline(pts), m.width, Cap::Round, Join::Round, c)]
        }
        (Shape::Span(a, b), Tool::Arrow) => arrow(*a, *b, m.width, c),
        (Shape::Span(a, b), Tool::Rect) => {
            let r = Rect::from_points(*a, *b);
            let w = m.width;
            let outer = Rect::new(r.x - w / 2.0, r.y - w / 2.0, r.w + w, r.h + w);
            vec![ring(border(&outer, w.min(4.0), w), c)]
        }
        (Shape::Span(a, b), Tool::Ellipse) => vec![stroke(
            ellipse(&Rect::from_points(*a, *b)),
            m.width,
            Cap::Butt,
            Join::Miter,
            c,
        )],
        (Shape::Span(a, b), Tool::Blur) => {
            let rect = Rect::from_points(*a, *b);
            if rect.w >= 1.0 && rect.h >= 1.0 {
                vec![Prim::Blocks { rect, px: m.width }]
            } else {
                Vec::new()
            }
        }
        (Shape::Span(a, b), Tool::Redact) => vec![Prim::Solid {
            rect: Rect::from_points(*a, *b),
            color: c.with_alpha(1.0),
        }],
        (Shape::Span(a, b), _) => vec![stroke(
            polyline(&[*a, *b]),
            m.width,
            Cap::Round,
            Join::Round,
            c,
        )],
        (Shape::Step { at, r, n }, _) => {
            let disc = Rect::new(at.x - r, at.y - r, r * 2.0, r * 2.0);
            let light = pale(c);
            let edge = if light {
                ink(6).with_alpha(0.2)
            } else {
                ink(5).with_alpha(0.9)
            };
            let label = n.to_string();
            let size = r * 1.15;
            let (tw, th) = text::measure(fonts.digits, &label, size);
            let origin = Point::new(at.x - tw / 2.0, at.y - th / 2.0);
            vec![
                fill(ellipse(&disc), c),
                ring(border(&disc, *r, (r / 8.0).max(1.5)), edge),
                fill(
                    text::outline(fonts.digits, &label, size, origin),
                    if light { ink(6) } else { ink(5) },
                ),
            ]
        }
        (Shape::Text { at, text, size, .. }, _) => {
            let edge = if pale(c) {
                ink(6).with_alpha(0.6)
            } else {
                ink(5).with_alpha(0.8)
            };
            let path = text::outline(fonts.text, text, *size, *at);
            if path.is_empty() {
                return Vec::new();
            }
            vec![
                stroke(path.clone(), TEXT_EDGE, Cap::Round, Join::Round, edge),
                fill(path, c),
            ]
        }
    }
}

pub fn ordered<'m>(marks: impl Iterator<Item = &'m Mark>) -> Vec<&'m Mark> {
    let (over, mut under): (Vec<&Mark>, Vec<&Mark>) = marks.partition(|m| m.tool == Tool::Redact);
    under.extend(over);
    under
}

pub fn picked_outline(bounds: &Rect) -> Vec<Seg> {
    border(
        &Rect::new(
            bounds.x - 4.0,
            bounds.y - 4.0,
            bounds.w + 8.0,
            bounds.h + 8.0,
        ),
        3.0,
        1.0,
    )
}

pub fn snapped(rect: &Rect, k: f64) -> Rect {
    let k = k.max(f64::MIN_POSITIVE);
    let x1 = (rect.x * k).floor();
    let y1 = (rect.y * k).floor();
    let x2 = (rect.right() * k).ceil();
    let y2 = (rect.bottom() * k).ceil();
    Rect::new(x1 / k, y1 / k, (x2 - x1) / k, (y2 - y1) / k)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FONTS: Fonts = Fonts {
        text: include_bytes!("../../../../assets/fonts/Inter-SemiBold.ttf"),
        digits: include_bytes!("../../../../assets/fonts/Inter-Bold.ttf"),
    };

    const RED: Color = Color {
        r: 1.0,
        g: 0.0,
        b: 0.0,
        a: 1.0,
    };

    fn span(tool: Tool, width: f64) -> Mark {
        Mark {
            tool,
            color: RED,
            width,
            shape: Shape::Span(Point::new(10.0, 10.0), Point::new(110.0, 60.0)),
        }
    }

    fn shapes(prims: &[Prim]) -> Vec<&Item> {
        prims
            .iter()
            .filter_map(|p| match p {
                Prim::Shape(item) => Some(item),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn every_tool_draws_something() {
        for tool in [Tool::Line, Tool::Arrow, Tool::Rect, Tool::Ellipse] {
            let prims = prims(&span(tool, 4.0), &[], &FONTS);
            assert!(!shapes(&prims).is_empty(), "{tool:?}");
        }
        let pen = Mark {
            tool: Tool::Pen,
            color: RED,
            width: 4.0,
            shape: Shape::Path(vec![Point::new(1.0, 1.0)]),
        };
        let drawn = prims(&pen, &[], &FONTS);
        assert_eq!(
            shapes(&drawn)[0].path.len(),
            2,
            "a dot is a zero length line"
        );
    }

    #[test]
    fn the_highlighter_is_translucent_and_square() {
        let m = Mark {
            tool: Tool::Highlighter,
            color: RED,
            width: 20.0,
            shape: Shape::Path(vec![Point::new(0.0, 0.0), Point::new(50.0, 0.0)]),
        };
        let drawn = prims(&m, &[], &FONTS);
        let item = shapes(&drawn)[0];
        assert!((item.color.a - HIGHLIGHT).abs() < 1e-6);
        assert_eq!(
            item.paint,
            Paint::Stroke {
                width: 20.0,
                cap: Cap::Square,
                join: Join::Round
            }
        );
    }

    #[test]
    fn blur_and_redact_are_not_vector_shapes() {
        assert_eq!(
            prims(&span(Tool::Blur, 10.0), &[], &FONTS),
            [Prim::Blocks {
                rect: Rect::new(10.0, 10.0, 100.0, 50.0),
                px: 10.0
            }]
        );
        let ghost = Mark {
            color: RED.with_alpha(0.2),
            ..span(Tool::Redact, 0.0)
        };
        assert_eq!(
            prims(&ghost, &[], &FONTS),
            [Prim::Solid {
                rect: Rect::new(10.0, 10.0, 100.0, 50.0),
                color: RED
            }]
        );
        let thin = Mark {
            shape: Shape::Span(Point::new(0.0, 0.0), Point::new(0.5, 30.0)),
            ..span(Tool::Blur, 10.0)
        };
        assert!(prims(&thin, &[], &FONTS).is_empty());
    }

    #[test]
    fn steps_and_text_use_the_fonts() {
        let step = Mark {
            tool: Tool::Step,
            color: RED,
            width: 0.0,
            shape: Shape::Step {
                at: Point::new(50.0, 50.0),
                r: 13.0,
                n: 12,
            },
        };
        let drawn = prims(&step, &[], &FONTS);
        let items = shapes(&drawn);
        assert_eq!(items.len(), 3);
        assert!(items[2].path.len() > 10);
        let word = Mark {
            tool: Tool::Text,
            color: RED,
            width: 0.0,
            shape: Shape::Text {
                at: Point::new(0.0, 0.0),
                text: "Merhaba".into(),
                size: 21.0,
                w: 0.0,
                h: 0.0,
            },
        };
        let drawn = prims(&word, &[], &FONTS);
        let items = shapes(&drawn);
        assert_eq!(items.len(), 2);
        assert!(matches!(items[0].paint, Paint::Stroke { width, .. } if width == TEXT_EDGE));
        assert_eq!(items[0].path, items[1].path);
    }

    #[test]
    fn redactions_are_drawn_last() {
        let marks = [
            span(Tool::Redact, 0.0),
            span(Tool::Line, 2.0),
            span(Tool::Blur, 6.0),
        ];
        let order: Vec<Tool> = ordered(marks.iter()).iter().map(|m| m.tool).collect();
        assert_eq!(order, [Tool::Line, Tool::Blur, Tool::Redact]);
    }

    #[test]
    fn snapping_covers_whole_device_pixels() {
        let r = snapped(&Rect::new(10.3, 10.6, 4.9, 3.5), 1.5);
        assert_eq!(r, Rect::new(10.0, 10.0, 5.0 + 1.0 / 3.0, 14.0 / 3.0));
        assert_eq!(
            snapped(&Rect::new(1.0, 2.0, 3.0, 4.0), 2.0),
            Rect::new(1.0, 2.0, 3.0, 4.0)
        );
    }
}
