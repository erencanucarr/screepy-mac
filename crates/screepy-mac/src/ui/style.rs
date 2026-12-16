use gpui::{Bounds, BoxShadow, Hsla, Pixels, Rgba, point, size};
use screepy_core::geom::Rect;
use screepy_core::theme::{Color, Theme};

pub fn color(c: Color) -> Hsla {
    Hsla::from(Rgba {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    })
}

pub fn opaque(rgba: [u8; 4]) -> Hsla {
    Hsla::from(Rgba {
        r: f32::from(rgba[0]) / 255.0,
        g: f32::from(rgba[1]) / 255.0,
        b: f32::from(rgba[2]) / 255.0,
        a: 1.0,
    })
}

/// True when a swatch of this colour would disappear on the bar behind it.
pub fn blends(fill: Hsla, ground: Hsla) -> bool {
    let (a, b) = (Rgba::from(fill), Rgba::from(ground));
    let far = (a.r - b.r)
        .abs()
        .max((a.g - b.g).abs())
        .max((a.b - b.b).abs());
    far < 0.12
}

pub fn swatch_edge(fill: Hsla, t: &Theme) -> Hsla {
    if blends(fill, color(t.c("bar"))) {
        color(t.c("text").with_alpha(0.55))
    } else {
        color(t.c("swatchEdge"))
    }
}

pub fn px(v: f64) -> Pixels {
    gpui::px(v as f32)
}

pub fn bounds(r: &Rect) -> Bounds<Pixels> {
    Bounds::new(
        point(px(r.x), px(r.y)),
        size(px(r.w.max(0.0)), px(r.h.max(0.0))),
    )
}

pub fn shadow(t: &Theme, depth: f64) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: color(t.c("shadow")),
        offset: point(px(0.0), px(t.m.shadow_y * depth)),
        blur_radius: px(t.m.shadow_blur * depth),
        spread_radius: px(-2.0),
        inset: false,
    }]
}

pub const SYSTEM_FONT: &str = ".SystemUIFont";
pub const SYSTEM_MONO: &str = "Menlo";

pub fn pick_font(installed: &[String], wanted: &str, fallback: &str) -> String {
    if installed.iter().any(|name| name == wanted) {
        wanted.to_owned()
    } else {
        fallback.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fonts_fall_back_to_the_system_ones() {
        let installed = vec!["Helvetica".to_owned(), "Inter".to_owned()];
        assert_eq!(pick_font(&installed, "Inter", SYSTEM_FONT), "Inter");
        assert_eq!(
            pick_font(&installed, "JetBrains Mono", SYSTEM_MONO),
            "Menlo"
        );
        assert_eq!(pick_font(&[], "Inter", SYSTEM_FONT), ".SystemUIFont");
    }

    #[test]
    fn a_swatch_that_matches_the_bar_gets_a_visible_edge() {
        use screepy_core::config::Config;
        let white = opaque([255, 255, 255, 255]);
        let red = opaque([229, 72, 77, 255]);
        let light = Theme::resolve(&Config::default(), false);
        let dark = Theme::resolve(&Config::default(), true);
        assert!(blends(white, color(light.c("bar"))));
        assert!(!blends(white, color(dark.c("bar"))));
        assert!(!blends(red, color(light.c("bar"))));
        assert_eq!(swatch_edge(red, &light), color(light.c("swatchEdge")));
        let ring = swatch_edge(white, &light);
        assert_ne!(ring, color(light.c("swatchEdge")));
        assert!(ring.a > 0.5 && ring.l < 0.3);
        assert_eq!(swatch_edge(white, &dark), color(dark.c("swatchEdge")));
    }

    #[test]
    fn colours_keep_their_alpha() {
        let c = color(Color {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 0.25,
        });
        assert!((c.a - 0.25).abs() < 1e-6);
        assert!((c.l - 1.0).abs() < 1e-6);
        assert_eq!(opaque([0, 0, 0, 0]).a, 1.0);
        assert_eq!(
            bounds(&Rect::new(1.0, 2.0, -5.0, 4.0)).size.width,
            gpui::px(0.0)
        );
    }
}
