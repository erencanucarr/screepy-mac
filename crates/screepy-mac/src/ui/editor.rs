use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, Bounds, ClickEvent, ContentMask, Div, Entity, FillOptions, FillRule, Hsla, LineCap,
    LineJoin, ParentElement, Path, PathBuilder, PathStyle, Pixels, Point as GPoint, SharedString,
    StrokeOptions, Styled, Window, div, fill, quad, transparent_black,
};
use screepy_core::capture::pixels;
use screepy_core::editor::bar::{self, Cmd, Layout, View};
use screepy_core::editor::draw::{self, Cap, Item, Join, Paint, Prim, Seg};
use screepy_core::editor::mark::{SIZE_MAX, SIZE_MIN, Tool, light, preset};
use screepy_core::editor::raster;
use screepy_core::geom::Rect;
use screepy_core::i18n::Strings;
use screepy_core::theme::Theme;

use super::overlay::{Shared, apply};
use super::style::{bounds, color, opaque, px};
use super::widgets::{self, Swatch, Tone, ToolButton};

// ---- pixelated blocks

type BlurKey = [u64; 5];

#[derive(Default)]
pub struct BlurCache {
    items: Vec<(BlurKey, Arc<Vec<Hsla>>)>,
}

impl BlurCache {
    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

const BLUR_ITEMS: usize = 64;

fn cells(s: &Shared, rect: &Rect, grid: (u32, u32), block: f64) -> Option<Arc<Vec<Hsla>>> {
    let key = [
        rect.x.to_bits(),
        rect.y.to_bits(),
        rect.w.to_bits(),
        rect.h.to_bits(),
        block.to_bits(),
    ];
    if let Some((_, found)) = s.blur.borrow().items.iter().find(|(k, _)| *k == key) {
        return Some(found.clone());
    }
    let crop = s.model.crop_of(rect)?;
    let scale = s.model.spans().then(|| s.model.scale_for(rect));
    let image = pixels::crop_desktop(&s.parts()?, scale, crop)?;
    let colours = raster::block_colours(&image, grid.0, grid.1);
    let made = Arc::new(colours.pixels().map(|p| opaque(p.0)).collect::<Vec<_>>());
    let mut cache = s.blur.borrow_mut();
    if cache.items.len() >= BLUR_ITEMS {
        cache.items.remove(0);
    }
    cache.items.push((key, made.clone()));
    Some(made)
}

// ---- the annotation layer of one surface

enum Drawn {
    Shape(Item),
    Blocks {
        rect: Rect,
        grid: (u32, u32),
        cells: Arc<Vec<Hsla>>,
    },
    Solid {
        rect: Rect,
        fill: Hsla,
    },
}

struct Entry {
    frame: Rect,
    caret: Rect,
    edge: Hsla,
    ink: Hsla,
}

pub struct Ink {
    page: Rect,
    scale: f64,
    drawn: Vec<Drawn>,
    outline: Option<(Vec<Seg>, Hsla)>,
    entry: Option<Entry>,
}

pub type InkCache = RefCell<BlurCache>;

pub fn ink(s: &Shared, index: usize) -> Option<Ink> {
    let ed = s.model.editor()?;
    let surface = s.model.surface_rect(index);
    let local = |r: Rect| r.translate(-surface.x, -surface.y);
    let selection = s.model.selection();
    let mut marks = ed.shown();
    marks.extend(ed.sample(&selection, s.model.mouse()));
    let mut drawn = Vec::new();
    for mark in draw::ordered(marks.iter()) {
        for prim in draw::prims(&mark.shifted(-surface.x, -surface.y), ed.inks(), ed.fonts()) {
            match prim {
                Prim::Shape(item) => drawn.push(Drawn::Shape(item)),
                Prim::Solid { rect, color: c } => drawn.push(Drawn::Solid {
                    rect,
                    fill: color(c),
                }),
                Prim::Blocks { rect, px: block } => {
                    let global = rect.translate(surface.x, surface.y).clamp_to(&selection);
                    if global.w < 1.0 || global.h < 1.0 {
                        continue;
                    }
                    let grid = raster::blocks(global.w, global.h, block);
                    if let Some(cells) = cells(s, &global, grid, block) {
                        drawn.push(Drawn::Blocks {
                            rect: local(global),
                            grid,
                            cells,
                        });
                    }
                }
            }
        }
    }
    let accent = color(s.theme.c("accent"));
    Some(Ink {
        page: local(selection),
        scale: s.model.scale_of(index),
        drawn,
        outline: ed
            .picked_bounds()
            .map(|b| (draw::picked_outline(&local(b)), accent)),
        entry: ed.entry().map(|e| Entry {
            frame: local(e.frame),
            caret: local(e.caret),
            edge: color(s.theme.c("bright").with_alpha(0.5)),
            ink: color(e.color),
        }),
    })
}

fn at(origin: GPoint<Pixels>, r: &Rect) -> Bounds<Pixels> {
    let mut b = bounds(r);
    b.origin.x += origin.x;
    b.origin.y += origin.y;
    b
}

pub fn path(segs: &[Seg], paint: Paint, origin: GPoint<Pixels>) -> Option<Path> {
    let style = match paint {
        Paint::Fill { even_odd } => PathStyle::Fill(FillOptions {
            fill_rule: if even_odd {
                FillRule::EvenOdd
            } else {
                FillRule::NonZero
            },
        }),
        Paint::Stroke { width, cap, join } => PathStyle::Stroke(StrokeOptions {
            line_width: width as f32,
            line_cap: match cap {
                Cap::Butt => LineCap::Butt,
                Cap::Round => LineCap::Round,
                Cap::Square => LineCap::Square,
            },
            line_join: match join {
                Join::Miter => LineJoin::Miter,
                Join::Round => LineJoin::Round,
            },
            miter_limit: 4.0,
        }),
    };
    let spot = |p: screepy_core::geom::Point| gpui::point(origin.x + px(p.x), origin.y + px(p.y));
    let mut builder = PathBuilder::fill().with_style(style);
    let mut open = false;
    for seg in segs {
        match *seg {
            Seg::Move(p) => {
                builder.move_to(spot(p));
                open = true;
            }
            Seg::Line(p) if open => builder.line_to(spot(p)),
            Seg::Quad(c, p) if open => builder.curve_to(spot(p), spot(c)),
            Seg::Cubic(a, b, p) if open => builder.cubic_bezier_to(spot(p), spot(a), spot(b)),
            Seg::Close if open => {
                builder.close();
                open = false;
            }
            _ => {}
        }
    }
    builder.build().ok()
}

pub fn paint_ink(ink: &Ink, area: Bounds<Pixels>, window: &mut Window) {
    let origin = area.origin;
    let mask = ContentMask {
        bounds: at(origin, &ink.page),
    };
    window.with_content_mask(Some(mask), |window| {
        for drawn in &ink.drawn {
            match drawn {
                Drawn::Shape(item) => {
                    if let Some(path) = path(&item.path, item.paint, origin) {
                        window.paint_path(path, color(item.color));
                    }
                }
                Drawn::Solid { rect, fill: c } => {
                    window.paint_quad(fill(at(origin, &draw::snapped(rect, ink.scale)), *c));
                }
                Drawn::Blocks { rect, grid, cells } => {
                    let (nx, ny) = (grid.0.max(1), grid.1.max(1));
                    let (bw, bh) = (rect.w / f64::from(nx), rect.h / f64::from(ny));
                    for (n, cell) in cells.iter().enumerate() {
                        let (i, j) = (n as u32 % nx, n as u32 / nx);
                        let block = Rect::new(
                            rect.x + f64::from(i) * bw,
                            rect.y + f64::from(j) * bh,
                            bw,
                            bh,
                        );
                        window.paint_quad(fill(at(origin, &block), *cell));
                    }
                }
            }
        }
    });
    if let Some((segs, tint)) = &ink.outline
        && let Some(path) = path(segs, Paint::Fill { even_odd: true }, origin)
    {
        window.paint_path(path, *tint);
    }
    if let Some(entry) = &ink.entry {
        window.paint_quad(quad(
            at(origin, &entry.frame),
            gpui::px(3.0),
            transparent_black(),
            gpui::px(1.0),
            entry.edge,
            gpui::BorderStyle::default(),
        ));
        window.paint_quad(fill(at(origin, &entry.caret), entry.ink));
    }
}

// ---- the edit bar

type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

fn send(cmd: Cmd, shared: &Entity<Shared>) -> OnClick {
    let shared = shared.clone();
    Box::new(move |_, _, cx| {
        apply(&shared, cx, |m, t| m.editor_command(cmd, t));
    })
}

struct Bar<'a> {
    v: View,
    theme: &'a Rc<Theme>,
    t: &'static Strings,
    shared: &'a Entity<Shared>,
    inks: Vec<Hsla>,
    strokes: Vec<f64>,
}

impl Bar<'_> {
    fn button(&self, icon: &str, tip: &str, keys: &str, cmd: Cmd) -> gpui::Stateful<Div> {
        self.toned(icon, tip, keys, cmd, Tone::Plain, false, false)
    }

    #[allow(clippy::too_many_arguments)]
    fn toned(
        &self,
        icon: &str,
        tip: &str,
        keys: &str,
        cmd: Cmd,
        tone: Tone,
        active: bool,
        disabled: bool,
    ) -> gpui::Stateful<Div> {
        widgets::tool_button(
            &ToolButton {
                id: format!("edit-{icon}").into(),
                icon,
                label: "",
                tip,
                keys,
                active,
                wide: false,
                tone,
                disabled,
            },
            self.theme,
            send(cmd, self.shared),
        )
    }

    fn tools(&self) -> Div {
        let mut group = widgets::group(self.theme);
        for tool in Tool::ALL {
            let key = tool.key().to_ascii_uppercase().to_string();
            group = group.child(self.toned(
                tool.name(),
                self.t.tip(tool.name()),
                &key,
                Cmd::Tool(tool),
                Tone::Plain,
                tool == self.v.tool && !self.v.picking,
                false,
            ));
        }
        group
    }

    fn inks(&self, lane: &str) -> Div {
        let v = &self.v;
        let t = self.theme.as_ref();
        let mut group = widgets::group(t);
        for (i, ink) in self.inks.iter().enumerate() {
            let name = self.t.colours.get(i).copied().unwrap_or_default();
            group = group.child(widgets::swatch(
                &Swatch {
                    id: format!("ink-{lane}-{i}").into(),
                    fill: *ink,
                    on: v.ink == i && !v.picking,
                    icon: None,
                    tip: name,
                    keys: &(i + 1).to_string(),
                },
                self.theme,
                send(Cmd::Ink(i), self.shared),
            ));
        }
        let dark = t.inks.get(6).copied().unwrap_or(t.c("bright"));
        let pale = t.inks.get(5).copied().unwrap_or(t.c("bright"));
        let tint = if light(v.custom) { dark } else { pale };
        group.child(widgets::swatch(
            &Swatch {
                id: format!("ink-{lane}-pick").into(),
                fill: color(v.custom),
                on: v.ink == self.inks.len() || v.picking,
                icon: Some(("picker", color(tint))),
                tip: self.t.pick_colour,
                keys: "I",
            },
            self.theme,
            send(Cmd::Pick, self.shared),
        ))
    }

    fn sizes(&self, lane: &str) -> Div {
        let v = &self.v;
        let t = self.theme.as_ref();
        let quick = preset(&self.strokes, v.size);
        let label = self.t.tip("size");
        let mut group = widgets::group(t);
        for (i, size) in self.strokes.iter().enumerate() {
            group = group.child(widgets::size_dot(
                format!("size-{lane}-{i}").into(),
                *size,
                quick == Some(i),
                color(v.colour),
                &format!("{label} · {size} px"),
                self.theme,
                send(Cmd::Size(i), self.shared),
            ));
        }
        group
            .child(widgets::nudge(
                "thinner",
                false,
                v.size > SIZE_MIN,
                self.t.tip("thinner"),
                "[",
                self.theme,
                send(Cmd::Grow(-1), self.shared),
            ))
            .child(widgets::size_value(
                bar::size_text(v.size),
                bar::STEPPER_VALUE,
                t,
            ))
            .child(widgets::nudge(
                "thicker",
                true,
                v.size < SIZE_MAX,
                self.t.tip("thicker"),
                "]",
                self.theme,
                send(Cmd::Grow(1), self.shared),
            ))
    }

    fn ink_button(&self, lane: usize) -> Div {
        let tip = format!("{} · {}", self.t.tip("colour"), self.t.tip("size"));
        widgets::group(self.theme).child(widgets::swatch(
            &Swatch {
                id: format!("ink-pop-{lane}").into(),
                fill: color(self.v.colour),
                on: self.v.popped,
                icon: None,
                tip: &tip,
                keys: "",
            },
            self.theme,
            send(Cmd::Pop(lane), self.shared),
        ))
    }

    fn tail(&self, row: Div) -> Div {
        let (t, v) = (self.t, &self.v);
        let sep = || widgets::separator(self.theme);
        let history = widgets::group(self.theme)
            .child(self.toned(
                "undo",
                t.tip("undo"),
                "⌘Z",
                Cmd::Undo,
                Tone::Plain,
                false,
                !v.can_undo,
            ))
            .child(self.toned(
                "redo",
                t.tip("redo"),
                "⇧⌘Z",
                Cmd::Redo,
                Tone::Plain,
                false,
                !v.can_redo,
            ));
        let actions = widgets::group(self.theme)
            .child(self.toned(
                "ocr",
                t.tip("ocr"),
                "O",
                Cmd::Ocr,
                Tone::Plain,
                false,
                !v.ocr,
            ))
            .child(self.button("pin", t.tip("pin"), "⌘P", Cmd::Pin))
            .child(self.button("save", t.save_copy, "⌘S", Cmd::Save))
            .child(self.button("copy", t.copy_only, "⌘C", Cmd::Copy));
        let finish = widgets::group(self.theme)
            .child(self.toned(
                "close",
                t.tip("close"),
                "Esc",
                Cmd::Cancel,
                Tone::Danger,
                false,
                false,
            ))
            .child(self.toned(
                "check",
                t.tip("check"),
                "Enter",
                Cmd::Done,
                Tone::Accent,
                false,
                false,
            ));
        row.child(history)
            .child(sep())
            .child(actions)
            .child(sep())
            .child(finish)
    }
}

pub fn edit_bar(s: &Shared, index: usize, shared: &Entity<Shared>) -> Option<Div> {
    let ed = s.model.editor()?;
    if s.model.home() != index {
        return None;
    }
    let theme = &s.theme;
    let m = &theme.m;
    let surface = s.model.surface_rect(index);
    let (vw, vh) = (surface.w, surface.h);
    let count = ed.inks().len();
    let layout = bar::layout_for(vw - 16.0, m, count);
    let (bw, bh) = bar::size(layout, m, count);
    let selection = s.model.selection().translate(-surface.x, -surface.y);
    let spot = bar::place(&selection, bw, bh, vw, vh);
    let v = ed.view();
    let b = Bar {
        v,
        theme,
        t: s.t,
        shared,
        inks: ed.inks().iter().map(|c| color(*c)).collect(),
        strokes: ed.strokes().to_vec(),
    };
    let sep = || widgets::separator(theme);
    let first = widgets::toolbar(theme).child(b.tools());
    let rows = match layout {
        Layout::Full => vec![
            b.tail(
                first
                    .child(sep())
                    .child(b.inks("bar"))
                    .child(sep())
                    .child(b.sizes("bar"))
                    .child(sep()),
            ),
        ],
        Layout::Compact => {
            vec![b.tail(first.child(sep()).child(b.ink_button(0)).child(sep()))]
        }
        Layout::Stacked => vec![
            first,
            b.tail(widgets::toolbar(theme).child(b.ink_button(1)).child(sep())),
        ],
    };
    let mut root = div().child(
        div()
            .absolute()
            .left(px(spot.x))
            .top(px(spot.y))
            .w(px(bw))
            .flex()
            .flex_col()
            .items_end()
            .gap(px(bar::ROW_GAP))
            .opacity(if ed.drawing() { 0.35 } else { 1.0 })
            .children(rows),
    );
    if v.popped && layout != Layout::Full {
        let pop = bar::pop_size(m, count);
        let rest = 8.0 * m.btn + 5.0 * m.gap + 2.0 * (m.group_gap * 2.0 + 1.0);
        let anchor = spot.x + bw
            - m.bar_pad
            - 1.0
            - rest
            - (m.group_gap * 2.0 + 1.0)
            - (m.swatch + 10.0) / 2.0;
        let (x, y) = bar::place_pop(anchor, &spot, bh, pop, vw, vh);
        root = root.child(
            div().absolute().left(px(x)).top(px(y)).child(
                widgets::toolbar(theme)
                    .child(b.inks("pop"))
                    .child(sep())
                    .child(b.sizes("pop")),
            ),
        );
    }
    if v.picking {
        let hint = div()
            .absolute()
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(widgets::pill(SharedString::from(s.t.pick_hint), theme));
        root = root.child(if spot.y + bh > vh - 70.0 {
            hint.top(px(24.0))
        } else {
            hint.bottom(px(24.0))
        });
    }
    Some(root)
}
