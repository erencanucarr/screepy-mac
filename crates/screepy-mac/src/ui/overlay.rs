use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context as _, Result};
use gpui::{
    App, Bounds, ClickEvent, Context, Corners, CursorStyle, DispatchPhase, Entity, FocusHandle,
    Hitbox, HitboxBehavior, Hsla, InteractiveElement, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, PathBuilder, Pixels,
    Point as GPoint, Render, RenderImage, ScrollDelta, SharedString, Styled, Window, canvas, div,
    fill, quad, transparent_black,
};
use image::{Frame, RgbaImage};
use screepy_core::capture::OutputInfo;
use screepy_core::capture::pixels::{self, Bgra};
use screepy_core::editor::bar::Cmd;
use screepy_core::editor::model::PREVIEW_MS;
use screepy_core::geom::{Handle, Point, Rect};
use screepy_core::i18n::Strings;
use screepy_core::overlay::{
    BarAction, BarState, CELLS, Key, Model, Mods, Outcome, Plan, ZOOM, hint_text,
};
use screepy_core::record::RecordRequest;
use screepy_core::scroll::ScrollRequest;
use screepy_core::shot::{Kind, Mode};
use screepy_core::theme::{Color, Theme};
use screepy_core::ui::cursor;

use super::editor;
use super::style::{bounds, color, opaque, px, shadow};
use super::widgets::{self, Tone, ToolButton};

pub struct Shot {
    pub display: u32,
    pub image: Arc<RenderImage>,
    pub width: u32,
    pub height: u32,
}

impl Shot {
    pub fn new(display: u32, width: u32, height: u32, bgra: Vec<u8>) -> Result<Shot> {
        let buffer = RgbaImage::from_raw(width, height, bgra)
            .context("the captured frame has the wrong size")?;
        Ok(Shot {
            display,
            image: Arc::new(RenderImage::new(vec![Frame::new(buffer)])),
            width,
            height,
        })
    }

    pub fn bgra(&self) -> Option<Bgra<'_>> {
        Bgra::new(self.width, self.height, self.image.as_bytes(0)?)
    }
}

pub enum Done {
    Cancel,
    Fire(Plan),
    Ocr(Plan),
    Pin(Plan),
    Record(RecordRequest),
    Scroll(ScrollRequest),
}

pub type OnDone = Rc<dyn Fn(Done, &mut App)>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pointer {
    pub surface: usize,
    pub x: f64,
    pub y: f64,
    pub over: bool,
}

pub struct Shared {
    pub model: Model,
    pub shots: Vec<Shot>,
    pub theme: Rc<Theme>,
    pub t: &'static Strings,
    pub pointer: Option<Pointer>,
    /// Draw the cursor in the view: the fallback for when Screepy could not become the
    /// active application and macOS ignores its cursors.
    pub draw_cursor: bool,
    pub blur: editor::InkCache,
    on_done: OnDone,
}

impl Shared {
    pub fn new(
        model: Model,
        shots: Vec<Shot>,
        theme: Rc<Theme>,
        t: &'static Strings,
        on_done: OnDone,
    ) -> Shared {
        Shared {
            model,
            shots,
            theme,
            t,
            pointer: None,
            draw_cursor: false,
            blur: editor::InkCache::default(),
            on_done,
        }
    }

    pub fn parts(&self) -> Option<Vec<(&OutputInfo, Bgra<'_>)>> {
        self.model
            .surfaces()
            .iter()
            .zip(&self.shots)
            .map(|(surface, shot)| Some((&surface.output, shot.bgra()?)))
            .collect()
    }

    pub fn crop(&self, plan: &Plan) -> Option<RgbaImage> {
        pixels::crop_desktop(&self.parts()?, plan.scale, plan.crop)
    }

    fn pixel(&self) -> Option<Color> {
        let (surface, (x, y)) = self.model.loupe_pixel();
        let [r, g, b, _] = self.shots.get(surface)?.bgra()?.pixel(x, y);
        Some(Color {
            r: f32::from(r) / 255.0,
            g: f32::from(g) / 255.0,
            b: f32::from(b) / 255.0,
            a: 1.0,
        })
    }
}

pub fn apply(
    shared: &Entity<Shared>,
    cx: &mut App,
    act: impl FnOnce(&mut Model, &Strings) -> Outcome,
) -> bool {
    let (outcome, on_done, flash) = shared.update(cx, |s, cx| {
        let before = s.model.editor().map(|ed| ed.tick());
        let outcome = act(&mut s.model, s.t);
        let flash = s
            .model
            .editor()
            .filter(|ed| ed.previewing() && Some(ed.tick()) != before)
            .map(|ed| ed.tick());
        cx.notify();
        (outcome, s.on_done.clone(), flash)
    });
    if let Some(tick) = flash {
        let shared = shared.downgrade();
        cx.spawn(async move |cx| {
            cx.background_executor()
                .timer(Duration::from_millis(PREVIEW_MS))
                .await;
            let _ = shared.update(cx, |s, cx| {
                if s.model.end_flash(tick) {
                    cx.notify();
                }
            });
        })
        .detach();
    }
    let handled = outcome.handled();
    match outcome {
        Outcome::Cancel => on_done(Done::Cancel, cx),
        Outcome::Fire(plan) => on_done(Done::Fire(plan), cx),
        Outcome::Ocr(plan) => on_done(Done::Ocr(plan), cx),
        Outcome::Pin(plan) => on_done(Done::Pin(plan), cx),
        Outcome::Record(req) => on_done(Done::Record(req), cx),
        Outcome::Scroll(req) => on_done(Done::Scroll(req), cx),
        Outcome::Handled | Outcome::Ignored => {}
    }
    handled
}

fn touch(shared: &Entity<Shared>, cx: &mut App, act: impl FnOnce(&mut Model)) {
    shared.update(cx, |s, cx| {
        act(&mut s.model);
        cx.notify();
    });
}

/// The system cursor for a cursor name of the core (CSS names, as on Linux).
pub fn cursor_style(name: &str) -> CursorStyle {
    match name {
        "crosshair" => CursorStyle::Crosshair,
        "move" => CursorStyle::OpenHand,
        "pointer" => CursorStyle::PointingHand,
        "text" => CursorStyle::IBeam,
        "n-resize" | "s-resize" | "ns-resize" => CursorStyle::ResizeUpDown,
        "e-resize" | "w-resize" | "ew-resize" => CursorStyle::ResizeLeftRight,
        "nw-resize" | "se-resize" | "nwse-resize" => CursorStyle::ResizeUpLeftDownRight,
        "ne-resize" | "sw-resize" | "nesw-resize" => CursorStyle::ResizeUpRightDownLeft,
        _ => CursorStyle::Arrow,
    }
}

pub fn readout_height(t: &Theme) -> f64 {
    (t.m.size_sm * 1.35).round() + 10.0
}

// ---- painting

struct Lens {
    cells: Vec<Hsla>,
    radius: f64,
    frame: Hsla,
    edge: Hsla,
}

struct Scene {
    image: Arc<RenderImage>,
    selection: Rect,
    idle: bool,
    scrim: Hsla,
    guide: Option<(Point, Hsla)>,
    frame: Hsla,
    knobs: Option<(f64, Hsla, Hsla)>,
    ink: Option<editor::Ink>,
    cursor: CursorStyle,
}

fn at(origin: GPoint<Pixels>, r: &Rect) -> Bounds<Pixels> {
    let mut b = bounds(r);
    b.origin.x += origin.x;
    b.origin.y += origin.y;
    b
}

fn paint_scrim(window: &mut Window, origin: GPoint<Pixels>, w: f64, h: f64, hole: &Rect, c: Hsla) {
    let l = hole.x.clamp(0.0, w);
    let t = hole.y.clamp(0.0, h);
    let r = hole.right().clamp(l, w);
    let b = hole.bottom().clamp(t, h);
    for part in [
        Rect::new(0.0, 0.0, w, t),
        Rect::new(0.0, b, w, h - b),
        Rect::new(0.0, t, l, b - t),
        Rect::new(r, t, w - r, b - t),
    ] {
        if part.w > 0.0 && part.h > 0.0 {
            window.paint_quad(fill(at(origin, &part), c));
        }
    }
}

fn paint_scene(scene: &Scene, area: Bounds<Pixels>, window: &mut Window) {
    let origin = area.origin;
    let (w, h) = (
        f64::from(f32::from(area.size.width)),
        f64::from(f32::from(area.size.height)),
    );
    if let Err(e) = window.paint_image(
        area,
        area,
        Corners::default(),
        scene.image.clone(),
        0,
        false,
    ) {
        screepy_core::log_warn!("cannot paint the frozen frame: {e:#}");
    }
    let hole = if scene.idle {
        Rect::default()
    } else {
        scene.selection
    };
    paint_scrim(window, origin, w, h, &hole, scene.scrim);
    if let Some((m, c)) = scene.guide {
        window.paint_quad(fill(at(origin, &Rect::new(0.0, m.y.round(), w, 1.0)), c));
        window.paint_quad(fill(at(origin, &Rect::new(m.x.round(), 0.0, 1.0, h)), c));
    }
    if scene.idle {
        return;
    }
    if let Some(ink) = &scene.ink {
        editor::paint_ink(ink, area, window);
    }
    let sel = scene.selection;
    let outline = Rect::new(sel.x - 1.0, sel.y - 1.0, sel.w + 2.0, sel.h + 2.0);
    window.paint_quad(quad(
        at(origin, &outline),
        gpui::px(0.0),
        transparent_black(),
        gpui::px(1.0),
        scene.frame,
        gpui::BorderStyle::default(),
    ));
    if let Some((k, knob_fill, knob_edge)) = scene.knobs {
        for handle in Handle::KNOBS {
            let p = handle.spot(&sel);
            let knob = Rect::new((p.x - k / 2.0).round(), (p.y - k / 2.0).round(), k, k);
            window.paint_quad(quad(
                at(origin, &knob),
                gpui::px(2.0),
                knob_fill,
                gpui::px(1.0),
                knob_edge,
                gpui::BorderStyle::default(),
            ));
        }
    }
}

fn paint_lens(lens: &Lens, area: Bounds<Pixels>, window: &mut Window) {
    let origin = area.origin;
    let n = CELLS as usize;
    let inner = gpui::px((lens.radius - 1.0).max(0.0) as f32);
    for (i, cell) in lens.cells.iter().enumerate() {
        let (cx, cy) = (i % n, i / n);
        let r = Rect::new(1.0 + cx as f64 * ZOOM, 1.0 + cy as f64 * ZOOM, ZOOM, ZOOM);
        let mut radii = Corners::default();
        match (cx, cy) {
            (0, 0) => radii.top_left = inner,
            (x, 0) if x == n - 1 => radii.top_right = inner,
            (0, y) if y == n - 1 => radii.bottom_left = inner,
            (x, y) if x == n - 1 && y == n - 1 => radii.bottom_right = inner,
            _ => {}
        }
        window.paint_quad(fill(at(origin, &r), *cell).corner_radii(radii));
    }
    let half = f64::from(CELLS / 2);
    let centre = Rect::new(half * ZOOM, half * ZOOM, ZOOM + 2.0, ZOOM + 2.0);
    window.paint_quad(quad(
        at(origin, &centre),
        gpui::px(0.0),
        transparent_black(),
        gpui::px(1.0),
        lens.frame,
        gpui::BorderStyle::default(),
    ));
    window.paint_quad(quad(
        area,
        gpui::px(lens.radius as f32),
        transparent_black(),
        gpui::px(1.0),
        lens.edge,
        gpui::BorderStyle::default(),
    ));
}

pub fn paint_cursor(name: &str, at: GPoint<Pixels>, ink: Hsla, edge: Hsla, window: &mut Window) {
    let shapes: Vec<Vec<GPoint<Pixels>>> = cursor::shape(name)
        .into_iter()
        .map(|polygon| {
            polygon
                .into_iter()
                .map(|(x, y)| gpui::point(at.x + px(x), at.y + px(y)))
                .collect()
        })
        .collect();
    for (builder, tint) in [
        (PathBuilder::stroke as fn(Pixels) -> PathBuilder, edge),
        (|_| PathBuilder::fill(), ink),
    ] {
        for points in &shapes {
            let mut path = builder(gpui::px(2.5));
            path.add_polygon(points, true);
            if let Ok(path) = path.build() {
                window.paint_path(path, tint);
            }
        }
    }
}

// ---- view

pub struct SurfaceView {
    shared: Entity<Shared>,
    index: usize,
    focus: FocusHandle,
}

impl SurfaceView {
    pub fn new(
        shared: Entity<Shared>,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&shared, |_, _, cx| cx.notify()).detach();
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Self {
            shared,
            index,
            focus,
        }
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let stroke = &event.keystroke;
        let Some(key) = Key::named(super::shortcut_key(stroke)) else {
            return;
        };
        let mods = Mods {
            command: stroke.modifiers.platform || stroke.modifiers.control,
            shift: stroke.modifiers.shift,
        };
        let text = stroke.key_char.clone();
        if apply(&self.shared, cx, |m, t| {
            m.key_text(key, mods, text.as_deref(), t)
        }) {
            cx.stop_propagation();
        }
    }

    fn scene(&self, s: &Shared) -> Option<Scene> {
        let model = &s.model;
        let t = s.theme.as_ref();
        let surface = model.surface_rect(self.index);
        let local = |r: Rect| r.translate(-surface.x, -surface.y);
        let selection = model.selection();
        let idle = selection.w <= 0.0 || selection.h <= 0.0;
        let chrome = model.chrome();
        let (vw, vh) = model.view_size();
        let m = model.mouse();
        let inside = m.x >= 0.0 && m.y >= 0.0 && m.x <= vw && m.y <= vh;
        Some(Scene {
            image: s.shots.get(self.index)?.image.clone(),
            selection: local(selection),
            idle,
            scrim: color(t.c(if idle { "scrimIdle" } else { "scrim" })),
            guide: (chrome.guides && inside && model.hovering()).then(|| {
                (
                    Point::new(m.x - surface.x, m.y - surface.y),
                    color(t.c("guide")),
                )
            }),
            frame: color(t.c("frame")),
            knobs: chrome.handles.then(|| {
                (
                    t.m.handle_size,
                    color(t.c("handle")),
                    color(t.c("handleEdge")),
                )
            }),
            ink: editor::ink(s, self.index),
            cursor: cursor_style(model.cursor()),
        })
    }

    fn stage(&self, scene: Scene) -> impl IntoElement + use<> {
        let shared = self.shared.clone();
        let index = self.index;
        canvas(
            |area, window, _| window.insert_hitbox(area, HitboxBehavior::Normal),
            move |area, hitbox: Hitbox, window, _| {
                paint_scene(&scene, area, window);
                window.set_cursor_style(scene.cursor, &hitbox);
                let origin = area.origin;
                let spot = move |p: GPoint<Pixels>| {
                    (
                        f64::from(f32::from(p.x - origin.x)),
                        f64::from(f32::from(p.y - origin.y)),
                    )
                };
                window.on_mouse_event({
                    let shared = shared.clone();
                    let hitbox = hitbox.clone();
                    move |event: &MouseDownEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble || !hitbox.is_hovered(window) {
                            return;
                        }
                        let (x, y) = spot(event.position);
                        let primary = event.button == MouseButton::Left;
                        let clicks = event.click_count;
                        let shift = event.modifiers.shift;
                        apply(&shared, cx, |m, t| {
                            m.enter(index);
                            m.set_shift(shift);
                            let p = m.at(index, x, y);
                            m.press(p, primary, clicks, t)
                        });
                        if primary {
                            shared.update(cx, |s, cx| {
                                if s.model.picking()
                                    && let Some(c) = s.pixel()
                                {
                                    s.model.pick(c);
                                    cx.notify();
                                }
                            });
                        }
                    }
                });
                window.on_mouse_event({
                    let shared = shared.clone();
                    let hitbox = hitbox.clone();
                    move |event: &MouseMoveEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble {
                            return;
                        }
                        let (x, y) = spot(event.position);
                        let over = hitbox.is_hovered(window);
                        let dragging = event.pressed_button == Some(MouseButton::Left);
                        let shift = event.modifiers.shift;
                        shared.update(cx, |s, _| {
                            s.pointer = Some(Pointer {
                                surface: index,
                                x,
                                y,
                                over: over || dragging,
                            });
                        });
                        touch(&shared, cx, |m| {
                            m.set_shift(shift);
                            if over || dragging {
                                m.enter(index);
                                let p = m.at(index, x, y);
                                m.motion(p);
                            } else {
                                m.leave(index);
                            }
                        });
                    }
                });
                window.on_mouse_event({
                    let shared = shared.clone();
                    move |event: &MouseUpEvent, phase, _, cx| {
                        if phase != DispatchPhase::Bubble || event.button != MouseButton::Left {
                            return;
                        }
                        let (x, y) = spot(event.position);
                        apply(&shared, cx, |m, t| {
                            let p = m.at(index, x, y);
                            m.release(p, t)
                        });
                    }
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    fn size_pill(&self, s: &Shared) -> Option<impl IntoElement + use<>> {
        let label = s.model.size_label()?;
        let surface = s.model.surface_rect(self.index);
        let sel = s.model.selection();
        let height = 22.0;
        let (x, y) = if sel.y < height + 12.0 {
            (sel.x + 8.0, sel.y + 8.0)
        } else {
            (sel.x, sel.y - height - 8.0)
        };
        Some(
            div()
                .absolute()
                .left(px(x - surface.x))
                .top(px(y - surface.y))
                .child(widgets::pill(label, &s.theme)),
        )
    }

    fn loupe(&self, s: &Shared) -> Option<impl IntoElement + use<>> {
        let t = s.theme.as_ref();
        let loupe = s.model.loupe(readout_height(t))?;
        let frame = s.shots.get(loupe.surface)?.bgra()?;
        let surface = s.model.surface_rect(self.index);
        let ground = color(t.c("ground"));
        let half = i64::from(CELLS / 2);
        let (px0, py0) = (i64::from(loupe.pixel.0), i64::from(loupe.pixel.1));
        let mut cells = Vec::with_capacity((CELLS * CELLS) as usize);
        for cy in 0..i64::from(CELLS) {
            for cx in 0..i64::from(CELLS) {
                let (x, y) = (px0 + cx - half, py0 + cy - half);
                let known =
                    x >= 0 && y >= 0 && x < i64::from(frame.width) && y < i64::from(frame.height);
                cells.push(if known {
                    opaque(frame.pixel(x as u32, y as u32))
                } else {
                    ground
                });
            }
        }
        let pixel = frame.pixel(loupe.pixel.0, loupe.pixel.1);
        let lens = Lens {
            cells,
            radius: t.m.radius_lg,
            frame: color(t.c("frame")),
            edge: color(t.c("barEdge")),
        };
        let glass = div()
            .absolute()
            .left(px(loupe.lens.x - surface.x))
            .top(px(loupe.lens.y - surface.y))
            .w(px(loupe.lens.w))
            .h(px(loupe.lens.h))
            .rounded(px(t.m.radius_lg))
            .bg(ground)
            .shadow(shadow(t, 1.0))
            .child(
                canvas(
                    |_, _, _| (),
                    move |area, (), window, _| paint_lens(&lens, area, window),
                )
                .size_full(),
            );
        let readout = div()
            .absolute()
            .left(px(loupe.readout.x - surface.x))
            .top(px(loupe.readout.y - surface.y))
            .w(px(loupe.readout.w))
            .h(px(loupe.readout.h))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(8.0))
            .rounded(px(t.m.radius))
            .bg(color(t.c("bar")))
            .border_1()
            .border_color(color(t.c("barEdge")))
            .shadow(shadow(t, 0.6))
            .text_size(px(t.m.size_sm))
            .text_color(color(t.c("bright")))
            .child(SharedString::from(format!(
                "{}, {}",
                loupe.pixel.0, loupe.pixel.1
            )))
            .child(
                div()
                    .w(px(10.0))
                    .h(px(10.0))
                    .rounded(px(2.0))
                    .bg(opaque(pixel))
                    .border_1()
                    .border_color(color(t.c("swatchEdge"))),
            )
            .child(
                div()
                    .font_family(SharedString::from(t.mono.clone()))
                    .text_color(color(t.c("dim")))
                    .child(SharedString::from(pixels::hex(pixel))),
            );
        Some(div().child(glass).child(readout))
    }

    fn pointer_layer(&self, s: &Shared) -> Option<impl IntoElement + use<>> {
        let pointer = s
            .pointer
            .filter(|p| s.draw_cursor && p.surface == self.index)?;
        let name = if pointer.over {
            s.model.cursor()
        } else {
            "default"
        };
        let ink = color(s.theme.c("handle"));
        let edge = color(s.theme.c("handleEdge"));
        Some(
            canvas(
                |_, _, _| (),
                move |area, (), window, _| {
                    let at =
                        gpui::point(area.origin.x + px(pointer.x), area.origin.y + px(pointer.y));
                    paint_cursor(name, at, ink, edge, window);
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
    }

    fn act(
        action: BarAction,
        shared: &Entity<Shared>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + use<> {
        let shared = shared.clone();
        move |_, _, cx| {
            apply(&shared, cx, |m, _| {
                m.bar_action(action);
                Outcome::Handled
            });
        }
    }

    fn bar_data(&self, s: &Shared) -> Option<BarData> {
        let state = s.model.bar();
        (state.visible && s.model.home() == self.index).then(|| BarData {
            state,
            kinds: s.model.kinds().to_vec(),
            has_windows: s.model.has_windows(),
            theme: s.theme.clone(),
            t: s.t,
        })
    }

    fn bar(data: &BarData, shared: &Entity<Shared>) -> impl IntoElement + use<> {
        let BarData {
            state,
            kinds: offered,
            has_windows,
            theme,
            t,
        } = data;
        let mut kinds = widgets::group(theme);
        for &kind in offered {
            kinds = kinds.child(widgets::tool_button(
                &ToolButton {
                    id: format!("kind-{}", kind.icon()).into(),
                    icon: kind.icon(),
                    label: "",
                    tip: t.kind_tip(kind),
                    keys: "R",
                    active: kind == state.kind,
                    wide: false,
                    tone: Tone::Plain,
                    disabled: false,
                },
                theme,
                Self::act(BarAction::Kind(kind), shared),
            ));
        }
        let mut modes = widgets::group(theme);
        for mode in Mode::ALL {
            if mode == Mode::Window && !has_windows {
                continue;
            }
            modes = modes.child(widgets::tool_button(
                &ToolButton {
                    id: format!("mode-{}", mode.icon()).into(),
                    icon: mode.icon(),
                    label: t.modes[mode.index()],
                    tip: t.tip(mode.icon()),
                    keys: if mode == Mode::Window { "Space" } else { "Tab" },
                    active: mode == state.mode,
                    wide: true,
                    tone: Tone::Plain,
                    disabled: false,
                },
                theme,
                Self::act(BarAction::Mode(mode), shared),
            ));
        }
        let mut bar = widgets::toolbar(theme)
            .child(kinds)
            .child(widgets::separator(theme))
            .child(modes);
        let mut extra = widgets::group(theme);
        let sound = state.kind == Kind::Video;
        if state.kind.takes_delay() {
            let label = if state.delay > 0 {
                (t.seconds)(state.delay)
            } else {
                String::new()
            };
            extra = extra.child(widgets::tool_button(
                &ToolButton {
                    id: "timer".into(),
                    icon: "timer",
                    label: &label,
                    tip: t.tip("timer"),
                    keys: "T",
                    active: state.delay > 0,
                    wide: false,
                    tone: Tone::Plain,
                    disabled: false,
                },
                theme,
                Self::act(BarAction::Delay, shared),
            ));
        }
        if sound {
            extra = extra
                .child(widgets::tool_button(
                    &ToolButton {
                        id: "audio".into(),
                        icon: if state.audio { "audio" } else { "mute" },
                        tip: if state.audio { t.audio_on } else { t.audio_off },
                        keys: "A",
                        active: state.audio,
                        ..ToolButton::default()
                    },
                    theme,
                    Self::act(BarAction::Audio, shared),
                ))
                .child(widgets::tool_button(
                    &ToolButton {
                        id: "mic".into(),
                        icon: if state.mic { "mic" } else { "mic-off" },
                        tip: if state.mic { t.mic_on } else { t.mic_off },
                        keys: "M",
                        active: state.mic,
                        ..ToolButton::default()
                    },
                    theme,
                    Self::act(BarAction::Mic, shared),
                ));
        }
        if state.kind.takes_delay() || sound {
            bar = bar.child(widgets::separator(theme)).child(extra);
        }
        let hint = if offered.len() > 1 {
            hint_text(t, state.kind, *has_windows)
        } else {
            t.mac.shot_hint.to_owned()
        };
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom(px(28.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(10.0))
            .child(bar)
            .child(widgets::pill(hint, theme).opacity(0.92))
    }
}

struct BarData {
    state: BarState,
    kinds: Vec<Kind>,
    has_windows: bool,
    theme: Rc<Theme>,
    t: &'static Strings,
}

impl Render for SurfaceView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shared = self.shared.clone();
        let s = shared.read(cx);
        let family = SharedString::from(s.theme.family.clone());
        let ink = color(s.theme.c("text"));
        let text_size = px(s.theme.m.size);
        let stage = self.scene(s).map(|scene| self.stage(scene));
        let pill = self.size_pill(s);
        let loupe = self.loupe(s);
        let bar = self.bar_data(s);
        let bar = bar.map(|data| Self::bar(&data, &shared));
        let edit_bar = editor::edit_bar(s, self.index, &shared);
        let scroll = shared.clone();
        let pointer = self.pointer_layer(s);
        div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_scroll(move |event, _, cx| {
                if !(event.modifiers.platform || event.modifiers.control) {
                    return;
                }
                let dy = match event.delta {
                    ScrollDelta::Pixels(p) => f32::from(p.y) / 20.0,
                    ScrollDelta::Lines(l) => l.y,
                };
                if dy.abs() >= 1.0 {
                    let step = if dy > 0.0 { 1 } else { -1 };
                    apply(&scroll, cx, |m, t| m.editor_command(Cmd::Grow(step), t));
                }
            })
            .relative()
            .size_full()
            .font_family(family)
            .text_size(text_size)
            .text_color(ink)
            .children(stage)
            .children(pill)
            .children(loupe)
            .children(bar)
            .children(edit_bar)
            .children(pointer)
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use std::cell::RefCell;

    use gpui::{AppContext, Modifiers, TestAppContext, VisualTestContext};
    use screepy_core::config::Config;
    use screepy_core::editor::mark::{Shape, Tool};
    use screepy_core::editor::model::Setup as EditorSetup;
    use screepy_core::editor::raster;
    use screepy_core::i18n::EN;
    use screepy_core::overlay::{Phase, Setup};

    use super::*;

    fn output() -> OutputInfo {
        OutputInfo {
            name: "1".into(),
            x: 0.0,
            y: 0.0,
            width: 800.0,
            height: 600.0,
        }
    }

    fn model() -> Model {
        model_with(None)
    }

    fn editing() -> Model {
        let theme = Theme::resolve(&Config::default(), true);
        model_with(Some(EditorSetup {
            inks: theme.inks.clone(),
            strokes: theme.strokes.clone(),
            bright: theme.c("bright"),
            ocr: true,
            sizes: None,
            fonts: crate::fonts::EDITOR,
        }))
    }

    fn model_with(editor: Option<EditorSetup>) -> Model {
        let setup = Setup {
            kind: Kind::Photo,
            kinds: vec![Kind::Photo],
            delays: vec![0, 3],
            delay: 0,
            audio: false,
            mic: false,
            has_windows: true,
            handle: 8.0,
            home: 0,
            editor,
        };
        let windows = vec![Rect::new(400.0, 50.0, 300.0, 200.0)];
        Model::new(vec![(output(), (800, 600))], windows, setup)
    }

    fn frame() -> Vec<u8> {
        let mut bgra = vec![0u8; 800 * 600 * 4];
        for (i, p) in bgra.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let x = (i % 800) as u8;
            p.copy_from_slice(&[x, 20, 200, 255]);
        }
        bgra
    }

    type Log = Rc<RefCell<Vec<Option<Plan>>>>;

    fn open(cx: &mut TestAppContext) -> (Entity<Shared>, Log, &mut VisualTestContext) {
        open_with(model(), cx)
    }

    fn open_with(
        model: Model,
        cx: &mut TestAppContext,
    ) -> (Entity<Shared>, Log, &mut VisualTestContext) {
        let log: Log = Rc::new(RefCell::new(Vec::new()));
        let seen = log.clone();
        let on_done: OnDone = Rc::new(move |done, _| {
            seen.borrow_mut().push(match done {
                Done::Cancel | Done::Record(_) | Done::Scroll(_) => None,
                Done::Fire(plan) | Done::Ocr(plan) | Done::Pin(plan) => Some(plan),
            });
        });
        let theme = Rc::new(Theme::resolve(&Config::default(), true));
        let shot = Shot::new(1, 800, 600, frame()).unwrap();
        let shared = cx.new(|_| Shared::new(model, vec![shot], theme, &EN, on_done));
        let for_view = shared.clone();
        let (_, cx) = cx.add_window_view(|window, cx| SurfaceView::new(for_view, 0, window, cx));
        cx.run_until_parked();
        (shared, log, cx)
    }

    fn spot(x: f32, y: f32) -> GPoint<Pixels> {
        gpui::point(gpui::px(x), gpui::px(y))
    }

    #[test]
    fn core_cursor_names_map_to_system_cursors() {
        assert_eq!(cursor_style("crosshair"), CursorStyle::Crosshair);
        assert_eq!(
            cursor_style("nwse-resize"),
            CursorStyle::ResizeUpLeftDownRight
        );
        assert_eq!(
            cursor_style("ne-resize"),
            CursorStyle::ResizeUpRightDownLeft
        );
        assert_eq!(cursor_style("w-resize"), CursorStyle::ResizeLeftRight);
        assert_eq!(cursor_style("s-resize"), CursorStyle::ResizeUpDown);
        assert_eq!(cursor_style("text"), CursorStyle::IBeam);
        assert_eq!(cursor_style("default"), CursorStyle::Arrow);
        for handle in Handle::KNOBS {
            assert_ne!(cursor_style(handle.cursor()), CursorStyle::Arrow);
        }
    }

    #[gpui::test]
    fn the_cursor_is_drawn_only_as_a_fallback(cx: &mut TestAppContext) {
        let (shared, _, cx) = open(cx);
        cx.simulate_mouse_move(spot(100.0, 100.0), None, Modifiers::default());
        let drawn = |cx: &mut VisualTestContext| {
            shared.read_with(cx, |s, _| s.draw_cursor && s.pointer.is_some())
        };
        assert!(!drawn(cx));
        shared.update(cx, |s, cx| {
            s.draw_cursor = true;
            cx.notify();
        });
        cx.run_until_parked();
        assert!(drawn(cx));
    }

    #[gpui::test]
    fn keys_reach_the_model_through_the_view(cx: &mut TestAppContext) {
        let (shared, log, cx) = open(cx);
        let mode = |cx: &mut VisualTestContext| shared.read_with(cx, |s, _| s.model.mode());
        assert_eq!(mode(cx), Mode::Region);
        cx.simulate_keystrokes("tab");
        assert_eq!(mode(cx), Mode::Window);
        cx.simulate_keystrokes("tab");
        assert_eq!(mode(cx), Mode::Screen);
        cx.simulate_keystrokes("shift-tab");
        assert_eq!(mode(cx), Mode::Window);
        cx.simulate_keystrokes("space");
        assert_eq!(mode(cx), Mode::Window);
        cx.simulate_keystrokes("t");
        assert_eq!(shared.read_with(cx, |s, _| s.model.seconds()), 3);
        assert!(log.borrow().is_empty());
        cx.simulate_keystrokes("escape");
        assert_eq!(*log.borrow(), [None]);
    }

    #[gpui::test]
    fn a_drag_selects_and_enter_fires_the_plan(cx: &mut TestAppContext) {
        let (shared, log, cx) = open(cx);
        let none = Modifiers::default();
        cx.simulate_mouse_move(spot(100.0, 100.0), None, none);
        assert!(shared.read_with(cx, |s, _| s.model.hovering()));
        assert_eq!(
            shared.read_with(cx, |s, _| s.pointer),
            Some(Pointer {
                surface: 0,
                x: 100.0,
                y: 100.0,
                over: true
            })
        );
        assert_eq!(
            shared.read_with(cx, |s, _| s.model.mouse()),
            Point::new(100.0, 100.0)
        );
        cx.simulate_mouse_down(spot(100.0, 100.0), MouseButton::Left, none);
        cx.simulate_mouse_move(spot(300.0, 250.0), MouseButton::Left, none);
        assert!(shared.read_with(cx, |s, _| s.model.selecting()));
        cx.simulate_mouse_up(spot(300.0, 250.0), MouseButton::Left, none);
        shared.read_with(cx, |s, _| {
            assert_eq!(s.model.phase(), Phase::Adjust);
            assert_eq!(s.model.selection(), Rect::new(100.0, 100.0, 200.0, 150.0));
        });
        assert!(log.borrow().is_empty());
        cx.simulate_keystrokes("enter");
        let fired = log.borrow_mut().pop().flatten().expect("a plan");
        assert_eq!((fired.crop.w, fired.crop.h), (200, 150));
        let image = shared.read_with(cx, |s, _| s.crop(&fired)).expect("a crop");
        assert_eq!((image.width(), image.height()), (200, 150));
        assert_eq!(image.get_pixel(0, 0).0, [200, 20, 100, 255]);
    }

    #[gpui::test]
    fn a_recording_starts_with_the_sound_chosen_on_the_bar(cx: &mut TestAppContext) {
        let setup = Setup {
            kind: Kind::Video,
            kinds: vec![Kind::Photo, Kind::Video],
            delays: vec![0, 3],
            delay: 0,
            audio: false,
            mic: false,
            has_windows: true,
            handle: 8.0,
            home: 0,
            editor: None,
        };
        let model = Model::new(vec![(output(), (800, 600))], Vec::new(), setup);
        let asked = Rc::new(RefCell::new(Vec::new()));
        let seen = asked.clone();
        let on_done: OnDone = Rc::new(move |done, _| {
            if let Done::Record(req) = done {
                seen.borrow_mut().push(req);
            }
        });
        let theme = Rc::new(Theme::resolve(&Config::default(), true));
        let shot = Shot::new(1, 800, 600, frame()).unwrap();
        let shared = cx.new(|_| Shared::new(model, vec![shot], theme, &EN, on_done));
        let for_view = shared.clone();
        let (_, cx) = cx.add_window_view(|window, cx| SurfaceView::new(for_view, 0, window, cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("a");
        cx.simulate_keystrokes("m");
        cx.simulate_keystrokes("t");
        let bar = shared.read_with(cx, |s, _| s.model.bar());
        assert!(bar.audio && bar.mic);
        assert_eq!(bar.delay, 3);
        let none = Modifiers::default();
        cx.simulate_mouse_down(spot(100.0, 100.0), MouseButton::Left, none);
        cx.simulate_mouse_move(spot(300.0, 250.0), MouseButton::Left, none);
        cx.simulate_mouse_up(spot(300.0, 250.0), MouseButton::Left, none);
        let req = asked.borrow_mut().pop().expect("a recording request");
        assert_eq!(req.kind, Kind::Video);
        assert_eq!((req.crop.w, req.crop.h), (200, 150));
        assert!(req.audio && req.mic && !req.full);
        assert_eq!(req.delay, 3);
    }

    #[gpui::test]
    fn the_bar_switches_modes_without_starting_a_selection(cx: &mut TestAppContext) {
        let (shared, log, cx) = open(cx);
        let size = cx.update(|window, _| window.viewport_size());
        let (w, h) = (f32::from(size.width), f32::from(size.height));
        let none = Modifiers::default();
        let mut hit = None;
        for step in 0..60 {
            let at = spot(w / 2.0 - 150.0 + step as f32 * 5.0, h - 28.0 - 32.0 - 20.0);
            cx.simulate_mouse_move(at, None, none);
            cx.simulate_click(at, none);
            if shared.read_with(cx, |s, _| s.model.mode()) == Mode::Screen {
                hit = Some(at);
                break;
            }
            shared.update(cx, |s, _| s.model.set_mode(Mode::Region));
        }
        assert!(hit.is_some(), "no click reached the screen mode button");
        shared.read_with(cx, |s, _| {
            assert_eq!(s.model.phase(), Phase::Aim);
            assert!(!s.model.selecting());
        });
        assert!(log.borrow().is_empty());
    }

    fn pull(cx: &mut VisualTestContext, from: (f32, f32), to: (f32, f32)) {
        let none = Modifiers::default();
        cx.simulate_mouse_move(spot(from.0, from.1), None, none);
        cx.simulate_mouse_down(spot(from.0, from.1), MouseButton::Left, none);
        cx.simulate_mouse_move(spot(to.0, to.1), MouseButton::Left, none);
        cx.simulate_mouse_up(spot(to.0, to.1), MouseButton::Left, none);
    }

    #[gpui::test]
    fn the_editor_draws_types_and_copies(cx: &mut TestAppContext) {
        let (shared, log, cx) = open_with(editing(), cx);
        let marks = |cx: &mut VisualTestContext| {
            shared.read_with(cx, |s, _| {
                s.model
                    .editor()
                    .map(|ed| ed.marks().to_vec())
                    .unwrap_or_default()
            })
        };
        pull(cx, (100.0, 100.0), (500.0, 400.0));
        assert!(shared.read_with(cx, |s, _| s.model.editor().is_some()));
        cx.simulate_keystrokes("r");
        pull(cx, (150.0, 150.0), (300.0, 250.0));
        assert_eq!(marks(cx).len(), 1);
        assert_eq!(marks(cx)[0].tool, Tool::Rect);
        cx.simulate_keystrokes("t");
        pull(cx, (200.0, 300.0), (200.0, 300.0));
        assert!(shared.read_with(cx, |s, _| {
            s.model.editor().is_some_and(|ed| ed.typing().is_some())
        }));
        cx.simulate_keystrokes("shift-m->M s->ş x backspace enter");
        let Shape::Text { text, .. } = &marks(cx)[1].shape else {
            panic!("expected a text mark");
        };
        assert_eq!(text, "Mş");
        cx.simulate_keystrokes("b");
        pull(cx, (320.0, 150.0), (450.0, 250.0));
        cx.simulate_keystrokes("x");
        pull(cx, (320.0, 300.0), (450.0, 350.0));
        cx.simulate_keystrokes("n");
        pull(cx, (120.0, 120.0), (120.0, 120.0));
        assert_eq!(marks(cx).len(), 5);
        assert_eq!(shared.read_with(cx, |s, _| s.blur.borrow().len()), 1);
        cx.simulate_keystrokes("cmd-z");
        assert_eq!(marks(cx).len(), 4);
        cx.simulate_keystrokes("]");
        assert!(shared.read_with(cx, |s, _| {
            s.model.editor().is_some_and(|ed| ed.previewing())
        }));
        cx.executor()
            .advance_clock(Duration::from_millis(PREVIEW_MS + 50));
        cx.run_until_parked();
        assert!(!shared.read_with(cx, |s, _| {
            s.model.editor().is_some_and(|ed| ed.previewing())
        }));
        assert!(log.borrow().is_empty());
        cx.simulate_keystrokes("cmd-c");
        let fired = log.borrow_mut().pop().flatten().expect("a plan");
        assert!(fired.copy_only);
        assert_eq!(fired.marks.len(), 4);
        let base = shared.read_with(cx, |s, _| s.crop(&fired)).expect("a crop");
        let theme = Theme::resolve(&Config::default(), true);
        let flat = raster::flatten(
            &base,
            &fired.rect,
            &fired.marks,
            &theme.inks,
            &crate::fonts::EDITOR,
        )
        .expect("a flattened image");
        assert_eq!(flat.dimensions(), (400, 300));
        assert_eq!(flat.get_pixel(300, 225).0, [0, 0, 0, 255], "redacted");
        assert_ne!(
            flat.get_pixel(50, 100),
            base.get_pixel(50, 100),
            "the rectangle edge"
        );
        assert_eq!(flat.get_pixel(10, 290), base.get_pixel(10, 290));
    }

    #[gpui::test]
    fn picking_a_colour_reads_the_frozen_frame(cx: &mut TestAppContext) {
        let (shared, _, cx) = open_with(editing(), cx);
        pull(cx, (100.0, 100.0), (500.0, 400.0));
        cx.simulate_keystrokes("i");
        assert!(shared.read_with(cx, |s, _| s.model.picking()));
        pull(cx, (120.0, 200.0), (120.0, 200.0));
        let view = shared.read_with(cx, |s, _| s.model.editor().map(|ed| ed.view()));
        let view = view.expect("an editor");
        assert!(!view.picking);
        let rgb = |c: Color| [c.r, c.g, c.b].map(|v| (v * 255.0).round() as u8);
        assert_eq!(rgb(view.colour), [200, 20, 120]);
        assert!(shared.read_with(cx, |s, _| {
            s.model.editor().is_some_and(|ed| ed.marks().is_empty())
        }));
    }
}
