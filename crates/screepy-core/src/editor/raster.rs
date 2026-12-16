use image::RgbaImage;
use tiny_skia::{
    FillRule, LineCap, LineJoin, Paint as SkPaint, Path, PathBuilder, Pixmap, Stroke, Transform,
};

use super::draw::{self, Cap, Fonts, Item, Join, Paint, Prim, Seg};
use super::mark::{Mark, Shape, Tool};
use crate::geom::Rect;
use crate::theme::Color;

// ---- pixelate

pub fn blocks(w: f64, h: f64, px: f64) -> (u32, u32) {
    let px = px.max(1.0);
    (
        ((w / px).ceil() as u32).max(1),
        ((h / px).ceil() as u32).max(1),
    )
}

pub fn pixelate(img: &RgbaImage, x: f64, y: f64, w: f64, h: f64, nx: u32, ny: u32) -> RgbaImage {
    let (iw, ih) = (img.width(), img.height());
    let mut out = RgbaImage::new(nx.max(1), ny.max(1));
    if iw == 0 || ih == 0 {
        return out;
    }
    let span = |start: f64, len: f64, n: u32, i: u32, max: u32| {
        let a = start + len * f64::from(i) / f64::from(n);
        let b = start + len * f64::from(i + 1) / f64::from(n);
        let lo = (a.floor().max(0.0) as u32).min(max - 1);
        let hi = (b.ceil().max(0.0) as u32).clamp(lo + 1, max);
        (lo, hi)
    };
    for j in 0..out.height() {
        let (y0, y1) = span(y, h, ny, j, ih);
        for i in 0..out.width() {
            let (x0, x1) = span(x, w, nx, i, iw);
            let mut sum = [0u64; 3];
            let mut n = 0u64;
            for yy in y0..y1 {
                for xx in x0..x1 {
                    let p = img.get_pixel(xx, yy).0;
                    sum[0] += u64::from(p[0]);
                    sum[1] += u64::from(p[1]);
                    sum[2] += u64::from(p[2]);
                    n += 1;
                }
            }
            let n = n.max(1);
            out.put_pixel(
                i,
                j,
                image::Rgba([
                    (sum[0] / n) as u8,
                    (sum[1] / n) as u8,
                    (sum[2] / n) as u8,
                    255,
                ]),
            );
        }
    }
    out
}

// ---- redact

pub fn cover(r: &Rect, sx: f64, sy: f64) -> (i64, i64, i64, i64) {
    (
        (r.x * sx).floor() as i64,
        (r.y * sy).floor() as i64,
        (r.right() * sx).ceil() as i64,
        (r.bottom() * sy).ceil() as i64,
    )
}

pub fn solid(c: Color) -> image::Rgba<u8> {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    image::Rgba([b(c.r), b(c.g), b(c.b), 255])
}

pub fn redact(img: &mut RgbaImage, origin: (i64, i64), scale: (f64, f64), marks: &[Mark]) {
    let (w, h) = (i64::from(img.width()), i64::from(img.height()));
    for m in marks {
        let (Tool::Redact, Shape::Span(a, b)) = (m.tool, &m.shape) else {
            continue;
        };
        let (x1, y1, x2, y2) = cover(&Rect::from_points(*a, *b), scale.0, scale.1);
        let px = solid(m.color);
        for y in (y1 - origin.1).max(0)..(y2 - origin.1).min(h) {
            for x in (x1 - origin.0).max(0)..(x2 - origin.0).min(w) {
                img.put_pixel(x as u32, y as u32, px);
            }
        }
    }
}

// ---- vector shapes

fn sk_path(segs: &[Seg]) -> Option<Path> {
    let mut b = PathBuilder::new();
    for seg in segs {
        match *seg {
            Seg::Move(p) => b.move_to(p.x as f32, p.y as f32),
            Seg::Line(p) => b.line_to(p.x as f32, p.y as f32),
            Seg::Quad(c, p) => b.quad_to(c.x as f32, c.y as f32, p.x as f32, p.y as f32),
            Seg::Cubic(c1, c2, p) => b.cubic_to(
                c1.x as f32,
                c1.y as f32,
                c2.x as f32,
                c2.y as f32,
                p.x as f32,
                p.y as f32,
            ),
            Seg::Close => b.close(),
        }
    }
    b.finish()
}

fn draw_item(pixmap: &mut Pixmap, item: &Item, transform: Transform) {
    let Some(path) = sk_path(&item.path) else {
        return;
    };
    let c = item.color;
    let mut paint = SkPaint::default();
    paint.set_color(
        tiny_skia::Color::from_rgba(
            c.r.clamp(0.0, 1.0),
            c.g.clamp(0.0, 1.0),
            c.b.clamp(0.0, 1.0),
            c.a.clamp(0.0, 1.0),
        )
        .unwrap_or(tiny_skia::Color::BLACK),
    );
    paint.anti_alias = true;
    match item.paint {
        Paint::Fill { even_odd } => {
            let rule = if even_odd {
                FillRule::EvenOdd
            } else {
                FillRule::Winding
            };
            pixmap.fill_path(&path, &paint, rule, transform, None);
        }
        Paint::Stroke { width, cap, join } => {
            let stroke = Stroke {
                width: width as f32,
                line_cap: match cap {
                    Cap::Butt => LineCap::Butt,
                    Cap::Round => LineCap::Round,
                    Cap::Square => LineCap::Square,
                },
                line_join: match join {
                    Join::Miter => LineJoin::Miter,
                    Join::Round => LineJoin::Round,
                },
                ..Stroke::default()
            };
            pixmap.stroke_path(&path, &paint, &stroke, transform, None);
        }
    }
}

// ---- pixel shapes

pub fn block_colours(img: &RgbaImage, nx: u32, ny: u32) -> RgbaImage {
    pixelate(
        img,
        0.0,
        0.0,
        f64::from(img.width()),
        f64::from(img.height()),
        nx,
        ny,
    )
}

fn draw_blocks(pixmap: &mut Pixmap, base: &RgbaImage, local: &Rect, px: f64, scale: (f64, f64)) {
    let whole = Rect::new(
        0.0,
        0.0,
        f64::from(base.width()) / scale.0,
        f64::from(base.height()) / scale.1,
    );
    let r = local.clamp_to(&whole);
    if r.w < 1.0 || r.h < 1.0 {
        return;
    }
    let (nx, ny) = blocks(r.w, r.h, px);
    let (x0, y0) = (r.x * scale.0, r.y * scale.1);
    let (w, h) = (r.w * scale.0, r.h * scale.1);
    let cells = pixelate(base, x0, y0, w, h, nx, ny);
    let (x1, y1, x2, y2) = cover(&r, scale.0, scale.1);
    let (pw, ph) = (i64::from(pixmap.width()), i64::from(pixmap.height()));
    let stride = pixmap.width() as usize * 4;
    let data = pixmap.data_mut();
    for y in y1.max(0)..y2.min(ph) {
        let j = (((y as f64 + 0.5 - y0) / h * f64::from(ny)).floor().max(0.0) as u32).min(ny - 1);
        for x in x1.max(0)..x2.min(pw) {
            let i =
                (((x as f64 + 0.5 - x0) / w * f64::from(nx)).floor().max(0.0) as u32).min(nx - 1);
            let at = y as usize * stride + x as usize * 4;
            data[at..at + 4].copy_from_slice(&cells.get_pixel(i, j).0);
        }
    }
}

fn draw_solid(pixmap: &mut Pixmap, local: &Rect, color: Color, scale: (f64, f64)) {
    let (x1, y1, x2, y2) = cover(local, scale.0, scale.1);
    let (pw, ph) = (i64::from(pixmap.width()), i64::from(pixmap.height()));
    let stride = pixmap.width() as usize * 4;
    let px = solid(color).0;
    let data = pixmap.data_mut();
    for y in y1.max(0)..y2.min(ph) {
        for x in x1.max(0)..x2.min(pw) {
            let at = y as usize * stride + x as usize * 4;
            data[at..at + 4].copy_from_slice(&px);
        }
    }
}

// ---- flatten at device resolution

pub fn flatten(
    base: &RgbaImage,
    page: &Rect,
    marks: &[Mark],
    inks: &[Color],
    fonts: &Fonts,
) -> Option<RgbaImage> {
    let (w, h) = base.dimensions();
    if w == 0 || h == 0 || page.w <= 0.0 || page.h <= 0.0 {
        return None;
    }
    if marks.is_empty() {
        return Some(base.clone());
    }
    let scale = (f64::from(w) / page.w, f64::from(h) / page.h);
    let mut raw = base.as_raw().clone();
    for p in raw.as_chunks_mut::<4>().0 {
        p[3] = 255;
    }
    let mut pixmap = Pixmap::from_vec(raw, tiny_skia::IntSize::from_wh(w, h)?)?;
    let transform = Transform::from_row(
        scale.0 as f32,
        0.0,
        0.0,
        scale.1 as f32,
        (-page.x * scale.0) as f32,
        (-page.y * scale.1) as f32,
    );
    for mark in draw::ordered(marks.iter()) {
        for prim in draw::prims(mark, inks, fonts) {
            match prim {
                Prim::Shape(item) => draw_item(&mut pixmap, &item, transform),
                Prim::Blocks { rect, px } => {
                    draw_blocks(
                        &mut pixmap,
                        base,
                        &rect.translate(-page.x, -page.y),
                        px,
                        scale,
                    );
                }
                Prim::Solid { rect, color } => {
                    draw_solid(&mut pixmap, &rect.translate(-page.x, -page.y), color, scale);
                }
            }
        }
    }
    let mut img = RgbaImage::from_raw(w, h, pixmap.take())?;
    for p in img.pixels_mut() {
        p.0[3] = 255;
    }
    let local: Vec<Mark> = marks
        .iter()
        .filter(|m| m.tool == Tool::Redact)
        .map(|m| m.shifted(-page.x, -page.y))
        .collect();
    redact(&mut img, (0, 0), scale, &local);
    Some(img)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Point;

    #[test]
    fn block_counts_round_up() {
        assert_eq!(blocks(100.0, 30.0, 10.0), (10, 3));
        assert_eq!(blocks(101.0, 1.0, 10.0), (11, 1));
        assert_eq!(blocks(0.0, 0.0, 6.0), (1, 1));
    }

    #[test]
    fn pixelate_averages_each_block() {
        let mut img = RgbaImage::new(4, 2);
        for (x, _, p) in img.enumerate_pixels_mut() {
            let v = if x < 2 { 0 } else { 200 };
            *p = image::Rgba([v, v, v, 255]);
        }
        let out = pixelate(&img, 0.0, 0.0, 4.0, 2.0, 2, 1);
        assert_eq!(out.dimensions(), (2, 1));
        assert_eq!(out.get_pixel(0, 0).0, [0, 0, 0, 255]);
        assert_eq!(out.get_pixel(1, 0).0, [200, 200, 200, 255]);
        let one = pixelate(&img, 0.0, 0.0, 4.0, 2.0, 1, 1);
        assert_eq!(one.get_pixel(0, 0).0, [100, 100, 100, 255]);
    }

    const BLACK: Color = Color {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 1.0,
    };

    fn pattern(w: u32, h: u32) -> RgbaImage {
        RgbaImage::from_fn(w, h, |x, y| {
            image::Rgba([
                (x * 7 + 3) as u8,
                (y * 11 + 5) as u8,
                ((x ^ y) * 13 + 1) as u8,
                255,
            ])
        })
    }

    fn box_mark(a: (f64, f64), b: (f64, f64), color: Color) -> Mark {
        Mark {
            tool: Tool::Redact,
            color,
            width: 0.0,
            shape: Shape::Span(Point::new(a.0, a.1), Point::new(b.0, b.1)),
        }
    }

    #[test]
    fn redact_leaves_only_the_fill_colour() {
        let before = pattern(64, 48);
        assert!(before.pixels().all(|p| p.0 != [0, 0, 0, 255]));
        let mut img = before.clone();
        let m = box_mark((40.0, 30.0), (10.0, 8.0), BLACK);
        redact(&mut img, (0, 0), (1.0, 1.0), &[m]);
        for (x, y, p) in img.enumerate_pixels() {
            if (10..40).contains(&x) && (8..30).contains(&y) {
                assert_eq!(p.0, [0, 0, 0, 255], "inside at {x},{y}");
            } else {
                assert_eq!(p, before.get_pixel(x, y), "outside at {x},{y}");
            }
        }
    }

    #[test]
    fn redact_ignores_ink_alpha_and_covers_partial_pixels() {
        let ink = Color {
            r: 1.0,
            g: 0.0,
            b: 0.5,
            a: 0.2,
        };
        assert_eq!(solid(ink).0, [255, 0, 128, 255]);
        let before = pattern(40, 40);
        let mut img = before.clone();
        let m = box_mark((10.3, 10.6), (15.2, 14.1), ink);
        assert_eq!(cover(&m.bounds(), 1.5, 1.5), (15, 15, 23, 22));
        redact(&mut img, (10, 10), (1.5, 1.5), &[m]);
        for (x, y, p) in img.enumerate_pixels() {
            if (5..13).contains(&x) && (5..12).contains(&y) {
                assert_eq!(p.0, [255, 0, 128, 255], "inside at {x},{y}");
            } else {
                assert_eq!(p, before.get_pixel(x, y), "outside at {x},{y}");
            }
        }
    }

    #[test]
    fn redact_clamps_to_the_image_and_skips_other_marks() {
        let before = pattern(8, 8);
        let mut img = before.clone();
        let blur = Mark {
            tool: Tool::Blur,
            ..box_mark((0.0, 0.0), (8.0, 8.0), BLACK)
        };
        redact(&mut img, (0, 0), (1.0, 1.0), &[blur]);
        assert_eq!(img, before);
        let all = box_mark((-50.0, -50.0), (500.0, 500.0), BLACK);
        redact(&mut img, (4, 4), (1.0, 1.0), &[all]);
        assert!(img.pixels().all(|p| p.0 == [0, 0, 0, 255]));
    }

    #[test]
    fn pixelate_clamps_outside_rects() {
        let img = RgbaImage::from_pixel(3, 3, image::Rgba([9, 8, 7, 255]));
        let out = pixelate(&img, -5.0, 2.5, 20.0, 9.0, 3, 2);
        assert!(out.pixels().all(|p| p.0 == [9, 8, 7, 255]));
    }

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

    fn white(w: u32, h: u32) -> RgbaImage {
        RgbaImage::from_pixel(w, h, image::Rgba([255, 255, 255, 255]))
    }

    fn mark(tool: Tool, a: (f64, f64), b: (f64, f64), width: f64) -> Mark {
        Mark {
            tool,
            color: RED,
            width,
            shape: Shape::Span(Point::new(a.0, a.1), Point::new(b.0, b.1)),
        }
    }

    #[test]
    fn no_marks_returns_the_frame_untouched() {
        let base = pattern(20, 10);
        let page = Rect::new(5.0, 5.0, 10.0, 5.0);
        assert_eq!(flatten(&base, &page, &[], &[], &FONTS), Some(base.clone()));
        assert_eq!(
            flatten(&RgbaImage::new(0, 0), &page, &[], &[], &FONTS),
            None
        );
    }

    #[test]
    fn a_line_is_drawn_at_device_resolution_relative_to_the_page() {
        let base = white(200, 100);
        let page = Rect::new(300.0, 200.0, 100.0, 50.0);
        let line = mark(Tool::Line, (320.0, 225.0), (380.0, 225.0), 4.0);
        let out = flatten(&base, &page, &[line], &[], &FONTS).unwrap();
        assert_eq!(out.dimensions(), (200, 100));
        assert_eq!(out.get_pixel(100, 50).0, [255, 0, 0, 255]);
        assert_eq!(out.get_pixel(100, 47).0, [255, 0, 0, 255]);
        assert_eq!(out.get_pixel(100, 53).0, [255, 0, 0, 255]);
        assert_eq!(out.get_pixel(100, 40).0, [255, 255, 255, 255]);
        assert_eq!(out.get_pixel(20, 50).0, [255, 255, 255, 255]);
        assert_eq!(out.get_pixel(60, 50).0, [255, 0, 0, 255]);
    }

    #[test]
    fn rectangles_and_ellipses_leave_their_middle_alone() {
        let base = white(100, 100);
        let page = Rect::new(0.0, 0.0, 100.0, 100.0);
        for tool in [Tool::Rect, Tool::Ellipse] {
            let m = mark(tool, (20.0, 20.0), (80.0, 80.0), 4.0);
            let out = flatten(&base, &page, &[m], &[], &FONTS).unwrap();
            assert_eq!(out.get_pixel(50, 50).0, [255, 255, 255, 255], "{tool:?}");
            assert_eq!(out.get_pixel(20, 50).0, [255, 0, 0, 255], "{tool:?}");
            assert_eq!(out.get_pixel(50, 80).0, [255, 0, 0, 255], "{tool:?}");
            assert_eq!(out.get_pixel(5, 5).0, [255, 255, 255, 255], "{tool:?}");
        }
    }

    #[test]
    fn the_highlighter_tints_without_hiding() {
        let base = white(100, 40);
        let page = Rect::new(0.0, 0.0, 100.0, 40.0);
        let m = Mark {
            tool: Tool::Highlighter,
            color: RED,
            width: 20.0,
            shape: Shape::Path(vec![Point::new(10.0, 20.0), Point::new(90.0, 20.0)]),
        };
        let out = flatten(&base, &page, &[m], &[], &FONTS).unwrap();
        let p = out.get_pixel(50, 20).0;
        assert_eq!(p[0], 255);
        assert!(p[1] > 130 && p[1] < 165, "{p:?}");
        assert_eq!(p[3], 255);
    }

    #[test]
    fn text_and_steps_leave_ink() {
        let base = white(200, 80);
        let page = Rect::new(0.0, 0.0, 200.0, 80.0);
        let word = Mark {
            tool: Tool::Text,
            color: RED,
            width: 0.0,
            shape: Shape::Text {
                at: Point::new(10.0, 10.0),
                text: "İğne".into(),
                size: 30.0,
                w: 0.0,
                h: 0.0,
            },
        };
        let step = Mark {
            tool: Tool::Step,
            color: RED,
            width: 0.0,
            shape: Shape::Step {
                at: Point::new(160.0, 40.0),
                r: 17.0,
                n: 3,
            },
        };
        let out = flatten(&base, &page, &[word, step], &[], &FONTS).unwrap();
        let red = |x0: u32, x1: u32| {
            (x0..x1)
                .flat_map(|x| (0..80).map(move |y| (x, y)))
                .filter(|(x, y)| out.get_pixel(*x, *y).0 == [255, 0, 0, 255])
                .count()
        };
        assert!(red(10, 100) > 150, "text pixels: {}", red(10, 100));
        assert!(red(143, 178) > 400, "disc pixels: {}", red(143, 178));
        assert_eq!(out.get_pixel(160, 26).0, [255, 0, 0, 255]);
    }

    #[test]
    fn blur_replaces_detail_with_block_averages() {
        let mut base = white(80, 40);
        for (x, _, p) in base.enumerate_pixels_mut() {
            if x % 2 == 0 {
                *p = image::Rgba([0, 0, 0, 255]);
            }
        }
        let page = Rect::new(100.0, 0.0, 40.0, 20.0);
        let m = mark(Tool::Blur, (110.0, 5.0), (130.0, 15.0), 10.0);
        let out = flatten(&base, &page, &[m], &[], &FONTS).unwrap();
        for y in 10..30 {
            for x in 20..60 {
                let p = out.get_pixel(x, y).0;
                assert!((120..=135).contains(&p[0]), "{x},{y}: {p:?}");
            }
        }
        assert_eq!(out.get_pixel(18, 20).0, [0, 0, 0, 255]);
        assert_eq!(out.get_pixel(61, 20).0, [255, 255, 255, 255]);
        assert_eq!(out.get_pixel(40, 8).0, [0, 0, 0, 255]);
    }

    #[test]
    fn redact_wins_over_everything_and_leaks_nothing() {
        let base = pattern(120, 80);
        let page = Rect::new(10.0, 10.0, 60.0, 40.0);
        let ink = Color {
            a: 0.3,
            ..super::super::mark::REDACT
        };
        let hidden = Mark {
            color: ink,
            ..mark(Tool::Redact, (20.3, 20.6), (50.2, 40.1), 0.0)
        };
        let over = mark(Tool::Line, (10.0, 30.0), (70.0, 30.0), 6.0);
        let out = flatten(&base, &page, &[hidden, over], &[], &FONTS).unwrap();
        for y in 21..61 {
            for x in 20..81 {
                assert_eq!(out.get_pixel(x, y).0, [0, 0, 0, 255], "{x},{y}");
            }
        }
        assert_eq!(out.get_pixel(10, 40).0, [255, 0, 0, 255]);
        assert_eq!(out.get_pixel(19, 10), base.get_pixel(19, 10));
    }
}
