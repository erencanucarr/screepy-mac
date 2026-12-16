use std::rc::Rc;

use gpui::{
    App, Bounds, Context, DisplayId, FontWeight, IntoElement, ParentElement, Pixels, Render,
    SharedString, Styled, Window, WindowBackgroundAppearance, WindowBounds, WindowKind,
    WindowOptions, div, point, size,
};
use screepy_core::config::Highlight;
use screepy_core::geom::Rect;
use screepy_core::i18n::Strings;
use screepy_core::record::{
    MicButton, SPOT_BORDER, SPOT_EDGE, SPOT_HALO, Session, StopButton, blend, clock, marks, rim,
};
use screepy_core::theme::Theme;

use super::style::{bounds, color, px};
use super::widgets::{self, Tone, ToolButton};

// ---- indicator

/// Room around the bar for its shadow.
pub const MARGIN: f64 = 12.0;
const DOT: f64 = 10.0;
const DOT_BOX: f64 = 16.0;
const CHAR_W: f64 = 0.64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Stop,
    Mic,
}

pub type OnAct = Rc<dyn Fn(Act, &mut App)>;

/// What the indicator shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Face {
    pub label: String,
    pub live: bool,
    pub stop: StopButton,
    pub mic: Option<MicButton>,
}

impl Face {
    pub fn of(session: &Session, t: &Strings) -> Face {
        Face {
            label: session.label(t),
            live: session.live(),
            stop: session.stop_button(t),
            mic: session.mic_button(t),
        }
    }
}

fn label_width(text: &str, theme: &Theme) -> f64 {
    (text.chars().count() as f64 * (theme.m.size + 1.5) * CHAR_W).ceil() + 6.0
}

fn clock_width(theme: &Theme) -> f64 {
    label_width(&clock(0), theme).max(label_width("00:00", theme))
}

/// The size of the indicator window: the bar in its widest state plus the margin.
pub fn window_size(theme: &Theme, t: &Strings, mic: bool) -> (f64, f64) {
    let m = &theme.m;
    let fixed = 2.0 * m.bar_pad + 2.0 + DOT_BOX + m.gap + m.group_gap;
    let buttons = |n: f64| n * m.btn + (n - 1.0) * m.gap;
    let running = clock_width(theme) + buttons(if mic { 2.0 } else { 1.0 });
    let saving = label_width(t.rec_saving, theme) + buttons(1.0);
    (
        (fixed + running.max(saving)).ceil() + 2.0 * MARGIN,
        m.btn + 2.0 * m.bar_pad + 2.0 + 2.0 * MARGIN,
    )
}

pub fn options(display: DisplayId, origin: gpui::Point<Pixels>, room: (f64, f64)) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            origin,
            size(px(room.0), px(room.1)),
        ))),
        display_id: Some(display),
        titlebar: None,
        window_background: WindowBackgroundAppearance::Transparent,
        focus: false,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        ..Default::default()
    }
}

pub struct IndicatorView {
    face: Face,
    theme: Rc<Theme>,
    on_act: OnAct,
}

impl IndicatorView {
    pub fn new(face: Face, theme: Rc<Theme>, on_act: OnAct) -> IndicatorView {
        IndicatorView {
            face,
            theme,
            on_act,
        }
    }

    pub fn face(&self) -> &Face {
        &self.face
    }

    pub fn set(&mut self, face: Face, cx: &mut Context<Self>) {
        if self.face != face {
            self.face = face;
            cx.notify();
        }
    }

    pub fn set_theme(&mut self, theme: Rc<Theme>, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    /// The click is reported after the event: during it this window is being updated
    /// and could not be given its new face, which left the old icon and tooltip behind.
    fn act(&self, act: Act) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static {
        let on_act = self.on_act.clone();
        move |_, _, cx| {
            let on_act = on_act.clone();
            cx.defer(move |cx| on_act(act, cx));
        }
    }
}

impl Render for IndicatorView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let t = theme.as_ref();
        let face = &self.face;
        let dot = div()
            .flex()
            .items_center()
            .justify_center()
            .w(px(DOT_BOX))
            .h(px(t.m.btn))
            .child(
                div()
                    .w(px(DOT))
                    .h(px(DOT))
                    .rounded(px(DOT / 2.0))
                    .bg(color(t.c(if face.live { "hot" } else { "dim" }))),
            );
        let label = div()
            .flex()
            .items_center()
            .min_w(px(clock_width(t)))
            .h(px(t.m.btn))
            .text_size(px(t.m.size + 1.5))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(color(t.c("text")))
            .whitespace_nowrap()
            .child(SharedString::from(face.label.clone()));
        let mut actions = widgets::group(t);
        if let Some(mic) = face.mic {
            actions = actions.child(widgets::tool_button(
                &ToolButton {
                    // One element per state: a tooltip that is showing goes with the
                    // state it describes.
                    id: format!("mic-{}", mic.tip).into(),
                    icon: mic.icon,
                    tip: mic.tip,
                    active: mic.on && mic.switchable,
                    disabled: !mic.switchable,
                    ..ToolButton::default()
                },
                theme,
                self.act(Act::Mic),
            ));
        }
        actions = actions.child(widgets::tool_button(
            &ToolButton {
                id: "stop".into(),
                icon: face.stop.icon,
                tip: face.stop.tip,
                tone: if face.stop.danger {
                    Tone::Danger
                } else {
                    Tone::Accent
                },
                disabled: !face.stop.enabled,
                ..ToolButton::default()
            },
            theme,
            self.act(Act::Stop),
        ));
        let bar = widgets::toolbar(t)
            .child(widgets::group(t).child(dot).child(label))
            .child(actions);
        div()
            .size_full()
            .flex()
            .items_start()
            .p(px(MARGIN))
            .font_family(SharedString::from(t.family.clone()))
            .child(bar)
    }
}

// ---- spotlight

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// The rectangle left clear, in the window's coordinates.
    pub hole: Rect,
    pub mode: Highlight,
    pub strength: f64,
    pub live: bool,
}

/// The four dimmed rectangles around the hole of a `w` by `h` window.
pub fn shade(hole: &Rect, w: f64, h: f64) -> [Rect; 4] {
    let top = hole.y.clamp(0.0, h);
    let bottom = hole.bottom().clamp(top, h);
    let left = hole.x.clamp(0.0, w);
    let right = hole.right().clamp(left, w);
    [
        Rect::new(0.0, 0.0, w, top),
        Rect::new(0.0, bottom, w, h - bottom),
        Rect::new(0.0, top, left, bottom - top),
        Rect::new(right, top, w - right, bottom - top),
    ]
}

pub struct SpotView {
    look: Look,
    room: (f64, f64),
    theme: Rc<Theme>,
}

impl SpotView {
    pub fn new(look: Look, room: (f64, f64), theme: Rc<Theme>) -> SpotView {
        SpotView { look, room, theme }
    }

    pub fn look(&self) -> &Look {
        &self.look
    }

    pub fn set_live(&mut self, live: bool, cx: &mut Context<Self>) {
        if self.look.live != live {
            self.look.live = live;
            cx.notify();
        }
    }

    pub fn restyle(
        &mut self,
        mode: Highlight,
        strength: f64,
        theme: Rc<Theme>,
        cx: &mut Context<Self>,
    ) {
        self.look.mode = mode;
        self.look.strength = strength;
        self.theme = theme;
        cx.notify();
    }
}

fn ring(r: &Rect, width: f64, ink: gpui::Hsla) -> gpui::Div {
    let b = bounds(r);
    div()
        .absolute()
        .left(b.origin.x)
        .top(b.origin.y)
        .w(b.size.width)
        .h(b.size.height)
        .border(px(width))
        .border_color(ink)
}

impl Render for SpotView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme.as_ref();
        let look = &self.look;
        let live = if look.live { 1.0 } else { 0.0 };
        let mut root = div().size_full().relative();
        if !marks(look.mode, look.strength) {
            return root;
        }
        if look.mode == Highlight::Border {
            let halo = t.c("scrimRecord").with_alpha(SPOT_HALO);
            let edge = blend(t.c("frame"), t.c("hot"), live);
            return root
                .child(ring(&rim(&look.hole, SPOT_BORDER + 1.0), 1.0, color(halo)))
                .child(ring(
                    &rim(&look.hole, SPOT_BORDER),
                    SPOT_BORDER,
                    color(edge),
                ));
        }
        let dim = color(t.c("scrimRecord").with_alpha(look.strength as f32));
        for part in shade(&look.hole, self.room.0, self.room.1) {
            if part.w > 0.0 && part.h > 0.0 {
                let b = bounds(&part);
                root = root.child(
                    div()
                        .absolute()
                        .left(b.origin.x)
                        .top(b.origin.y)
                        .w(b.size.width)
                        .h(b.size.height)
                        .bg(dim),
                );
            }
        }
        let edge = blend(t.c("frame"), t.c("guide"), live);
        root.child(ring(&rim(&look.hole, SPOT_EDGE), SPOT_EDGE, color(edge)))
    }
}

pub fn origin(display: Bounds<Pixels>, x: f64, y: f64) -> gpui::Point<Pixels> {
    point(display.origin.x + px(x), display.origin.y + px(y))
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use std::cell::{Cell, RefCell};

    use gpui::{Modifiers, MouseButton, TestAppContext};
    use screepy_core::capture::OutputInfo;
    use screepy_core::config::Config;
    use screepy_core::geom::PixelRect;
    use screepy_core::i18n::EN;
    use screepy_core::record::RecordRequest;
    use screepy_core::shot::Kind;

    use super::*;

    fn session(delay: u32, mic: bool) -> Session {
        Session::new(RecordRequest {
            kind: Kind::Video,
            output: OutputInfo {
                name: "1".into(),
                x: 0.0,
                y: 0.0,
                width: 1470.0,
                height: 956.0,
            },
            area: Rect::new(100.0, 50.0, 300.0, 200.0),
            crop: PixelRect {
                x: 200,
                y: 100,
                w: 600,
                h: 400,
            },
            k: 2.0,
            full: false,
            delay,
            audio: true,
            mic,
        })
    }

    #[test]
    fn the_window_fits_the_widest_state() {
        let theme = Theme::resolve(&Config::default(), true);
        let plain = window_size(&theme, &EN, false);
        let with_mic = window_size(&theme, &EN, true);
        assert!(with_mic.0 >= plain.0);
        assert_eq!(plain.1, with_mic.1);
        assert!(plain.0 > 2.0 * MARGIN + theme.m.btn + clock_width(&theme));
        assert!(plain.0 > label_width(EN.rec_saving, &theme) + theme.m.btn);
    }

    #[test]
    fn the_shade_leaves_the_hole_clear() {
        let hole = Rect::new(98.0, 48.0, 304.0, 204.0);
        let parts = shade(&hole, 1470.0, 956.0);
        let covered: f64 = parts.iter().map(|p| p.w * p.h).sum();
        assert!((covered - (1470.0 * 956.0 - 304.0 * 204.0)).abs() < 1e-6);
        for p in parts {
            let overlap = p.clamp_to(&hole);
            assert_eq!(overlap.w * overlap.h, 0.0);
        }
        let edge = shade(&Rect::new(-2.0, -2.0, 500.0, 300.0), 1470.0, 956.0);
        assert_eq!(edge[0].h, 0.0);
        assert_eq!(edge[2].w, 0.0);
        assert!(edge.iter().all(|p| p.w >= 0.0 && p.h >= 0.0));
    }

    #[gpui::test]
    fn the_indicator_follows_the_session_and_reports_clicks(cx: &mut TestAppContext) {
        let theme = Rc::new(Theme::resolve(&Config::default(), true));
        let log = Rc::new(RefCell::new(Vec::new()));
        let seen = log.clone();
        let on_act: OnAct = Rc::new(move |act, _| seen.borrow_mut().push(act));
        let mut s = session(2, true);
        let face = Face::of(&s, &EN);
        assert_eq!(face.label, "2");
        assert!(!face.live && face.stop.danger);
        let room = window_size(&theme, &EN, true);
        let for_view = theme.clone();
        let (view, cx) = cx.add_window_view(|_, _| IndicatorView::new(face, for_view, on_act));
        cx.run_until_parked();

        s.tick();
        s.tick();
        s.started();
        let face = Face::of(&s, &EN);
        assert_eq!(face.label, "0:00");
        view.update(cx, |v, cx| v.set(face, cx));
        cx.run_until_parked();
        assert!(view.read_with(cx, |v, _| v.face().live));

        let m = &theme.m;
        let y = MARGIN + 1.0 + m.bar_pad + m.btn / 2.0;
        let right = MARGIN + 1.0 + m.bar_pad + DOT_BOX + m.gap + clock_width(&theme) + m.group_gap;
        let mic = gpui::point(gpui::px((right + m.btn / 2.0) as f32), gpui::px(y as f32));
        let stop = gpui::point(
            gpui::px((right + m.btn + m.gap + m.btn / 2.0) as f32),
            gpui::px(y as f32),
        );
        assert!(f64::from(f32::from(stop.x)) < room.0 - MARGIN);
        cx.simulate_click(mic, Modifiers::default());
        cx.simulate_click(stop, Modifiers::default());
        assert_eq!(*log.borrow(), [Act::Mic, Act::Stop]);

        s.exited();
        view.update(cx, |v, cx| v.set(Face::of(&s, &EN), cx));
        cx.run_until_parked();
        log.borrow_mut().clear();
        cx.simulate_mouse_down(stop, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(stop, MouseButton::Left, Modifiers::default());
        cx.simulate_click(mic, Modifiers::default());
        assert!(
            log.borrow().is_empty(),
            "nothing can be clicked while saving"
        );
    }

    #[gpui::test]
    fn a_click_can_change_the_indicator_at_once(cx: &mut TestAppContext) {
        let theme = Rc::new(Theme::resolve(&Config::default(), true));
        let session = Rc::new(RefCell::new(session(0, true)));
        session.borrow_mut().tick();
        session.borrow_mut().started();
        let window: Rc<Cell<Option<gpui::WindowHandle<IndicatorView>>>> = Rc::default();
        let (state, slot) = (session.clone(), window.clone());
        let on_act: OnAct = Rc::new(move |act, cx| {
            assert_eq!(act, Act::Mic);
            state.borrow_mut().toggle_mic();
            let face = Face::of(&state.borrow(), &EN);
            let handle = slot.get().expect("the window is open");
            handle
                .update(cx, |v, _, cx| v.set(face, cx))
                .expect("the window takes its new face during the click");
        });
        let face = Face::of(&session.borrow(), &EN);
        assert_eq!(face.mic.map(|m| m.tip), Some(EN.mic_live));
        let for_view = theme.clone();
        let opened = cx.add_window(|_, _| IndicatorView::new(face, for_view, on_act));
        window.set(Some(opened));
        let view = opened.root(cx).unwrap();
        let cx = &mut gpui::VisualTestContext::from_window(opened.into(), cx);
        cx.run_until_parked();

        let m = &theme.m;
        let y = MARGIN + 1.0 + m.bar_pad + m.btn / 2.0;
        let right = MARGIN + 1.0 + m.bar_pad + DOT_BOX + m.gap + clock_width(&theme) + m.group_gap;
        let mic = gpui::point(gpui::px((right + m.btn / 2.0) as f32), gpui::px(y as f32));
        cx.simulate_click(mic, Modifiers::default());
        cx.run_until_parked();
        let shown = view.read_with(cx, |v, _| v.face().mic);
        assert_eq!(shown.map(|m| (m.on, m.tip)), Some((false, EN.mic_idle)));
        cx.simulate_click(mic, Modifiers::default());
        cx.run_until_parked();
        let shown = view.read_with(cx, |v, _| v.face().mic);
        assert_eq!(shown.map(|m| (m.on, m.tip)), Some((true, EN.mic_live)));
    }

    #[gpui::test]
    fn the_spotlight_can_change_while_it_is_shown(cx: &mut TestAppContext) {
        let theme = Rc::new(Theme::resolve(&Config::default(), true));
        let look = Look {
            hole: Rect::new(98.0, 48.0, 304.0, 204.0),
            mode: Highlight::Dim,
            strength: 0.5,
            live: false,
        };
        let for_view = theme.clone();
        let (view, cx) = cx.add_window_view(|_, _| SpotView::new(look, (1470.0, 956.0), for_view));
        cx.run_until_parked();
        view.update(cx, |v, cx| v.set_live(true, cx));
        view.update(cx, |v, cx| {
            v.restyle(Highlight::Border, 0.0, theme.clone(), cx)
        });
        cx.run_until_parked();
        let now = view.read_with(cx, |v, _| *v.look());
        assert!(now.live);
        assert_eq!(now.mode, Highlight::Border);
        view.update(cx, |v, cx| {
            v.restyle(Highlight::Off, 0.5, theme.clone(), cx)
        });
        cx.run_until_parked();
    }
}
