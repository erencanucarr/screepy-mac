use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, Context, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    Render, RenderImage, SharedString, Styled, Window, div, img,
};
use image::RgbaImage;
use screepy_core::geom::Rect;
use screepy_core::i18n::Strings;
use screepy_core::scroll::work::Panel;
use screepy_core::theme::Theme;

use super::card::render_image;
use super::record::MARGIN;
use super::style::{bounds, color, px};
use super::widgets::{self, Tone, ToolButton};

const THUMB_H: f64 = 48.0;
const BAR_H: f64 = 52.0;
const PILL_GAP: f64 = 8.0;
const PILL_PAD: f64 = 16.0;
const CHAR_W: f64 = 0.62;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Finish,
    Cancel,
}

pub type OnAct = Rc<dyn Fn(Act, &mut App)>;

fn pill_width(text: &str, theme: &Theme) -> f64 {
    (text.chars().count() as f64 * theme.m.size_sm * CHAR_W).ceil() + PILL_PAD
}

pub fn bar_size(theme: &Theme) -> (f64, f64) {
    let m = &theme.m;
    (
        2.0 * m.bar_pad + 2.0 + m.btn + m.group_gap + 3.0 * m.btn + 2.0 * m.gap,
        BAR_H.max(m.btn) + 2.0 * m.bar_pad + 2.0,
    )
}

/// The control window: the bar, the status text beside it and room for the shadow.
pub fn window_size(theme: &Theme, t: &Strings, max_height: u32) -> (f64, f64) {
    let bar = bar_size(theme);
    let pill = pill_width(&Panel::widest(t, max_height), theme);
    (bar.0 + PILL_GAP + pill + 2.0 * MARGIN, bar.1 + 2.0 * MARGIN)
}

pub struct ControlView {
    panel: Panel,
    preview: Option<(Arc<RenderImage>, f64)>,
    theme: Rc<Theme>,
    t: &'static Strings,
    focus: FocusHandle,
    on_act: OnAct,
}

impl ControlView {
    pub fn new(
        theme: Rc<Theme>,
        t: &'static Strings,
        on_act: OnAct,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ControlView {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        ControlView {
            panel: Panel::default(),
            preview: None,
            theme,
            t,
            focus,
            on_act,
        }
    }

    pub fn panel(&self) -> &Panel {
        &self.panel
    }

    pub fn has_preview(&self) -> bool {
        self.preview.is_some()
    }

    pub fn set(&mut self, panel: Panel, cx: &mut Context<Self>) {
        self.panel = panel;
        cx.notify();
    }

    pub fn set_preview(&mut self, preview: RgbaImage, cx: &mut Context<Self>) {
        let ratio = f64::from(preview.height()) / f64::from(preview.width().max(1));
        self.preview = Some((render_image(preview), ratio));
        cx.notify();
    }

    fn send(&self, act: Act, cx: &mut App) {
        let allowed = match act {
            Act::Finish => !self.panel.saving(),
            Act::Cancel => self.panel.can_cancel(),
        };
        if allowed {
            (self.on_act)(act, cx);
        }
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "enter" => self.send(Act::Finish, cx),
            "escape" => self.send(Act::Cancel, cx),
            _ => {}
        }
    }

    fn act(&self, act: Act) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static {
        let on_act = self.on_act.clone();
        move |_, _, cx| on_act(act, cx)
    }
}

impl Render for ControlView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme.clone();
        let t = theme.as_ref();
        let words = self.t;
        let saving = self.panel.saving();
        let lost = self.panel.lost();
        let thumb_w = t.m.btn - 4.0;
        let mut thumb = div()
            .relative()
            .w(px(thumb_w))
            .h(px(THUMB_H))
            .rounded(px(t.m.radius_sm))
            .overflow_hidden()
            .bg(color(t.c("ground")))
            .border_1()
            .border_color(color(t.c("thumbEdge")));
        if let Some((image, ratio)) = &self.preview {
            let h = thumb_w * ratio;
            thumb = thumb.child(
                img(image.clone())
                    .absolute()
                    .left_0()
                    .top(px(THUMB_H - h))
                    .w(px(thumb_w))
                    .h(px(h)),
            );
        }
        let state = widgets::tool_button(
            &ToolButton {
                id: "state".into(),
                icon: "scroll",
                tip: self.panel.status_text(words),
                active: !saving && !lost,
                tone: if lost { Tone::Danger } else { Tone::Plain },
                ..ToolButton::default()
            },
            &theme,
            |_, _, _| {},
        );
        let check = widgets::tool_button(
            &ToolButton {
                id: "check".into(),
                icon: "check",
                tip: words.tip("check"),
                keys: "Enter",
                tone: Tone::Accent,
                disabled: saving,
                ..ToolButton::default()
            },
            &theme,
            self.act(Act::Finish),
        );
        let close = widgets::tool_button(
            &ToolButton {
                id: "close".into(),
                icon: "close",
                tip: words.tip("close"),
                keys: "Esc",
                tone: Tone::Danger,
                disabled: saving,
                ..ToolButton::default()
            },
            &theme,
            self.act(Act::Cancel),
        );
        let bar = widgets::toolbar(t)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(t.m.btn))
                    .h(px(BAR_H.max(t.m.btn)))
                    .child(thumb),
            )
            .child(widgets::group(t).child(state).child(check).child(close));
        let mut pill = widgets::pill(self.panel.label(words), t);
        if lost {
            pill = pill.text_color(color(t.c("hot")));
        }
        div()
            .id("scroll-control")
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .items_start()
            .gap(px(PILL_GAP))
            .p(px(MARGIN))
            .font_family(SharedString::from(t.family.clone()))
            .on_key_down(cx.listener(Self::key))
            .child(bar)
            .child(div().pt(px(8.0)).child(pill))
    }
}

// ---- outline

pub struct OutlineView {
    area: Rect,
    lost: bool,
    theme: Rc<Theme>,
}

impl OutlineView {
    pub fn new(area: Rect, theme: Rc<Theme>) -> OutlineView {
        OutlineView {
            area,
            lost: false,
            theme,
        }
    }

    pub fn lost(&self) -> bool {
        self.lost
    }

    pub fn set_lost(&mut self, lost: bool, cx: &mut Context<Self>) {
        if self.lost != lost {
            self.lost = lost;
            cx.notify();
        }
    }
}

impl Render for OutlineView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let a = &self.area;
        let b = bounds(&Rect::new(a.x - 1.0, a.y - 1.0, a.w + 2.0, a.h + 2.0));
        let ink = self.theme.c(if self.lost { "hot" } else { "frame" });
        div().size_full().relative().child(
            div()
                .absolute()
                .left(b.origin.x)
                .top(b.origin.y)
                .w(b.size.width)
                .h(b.size.height)
                .border_1()
                .border_color(color(ink)),
        )
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use std::cell::RefCell;

    use gpui::{Modifiers, TestAppContext};
    use screepy_core::config::Config;
    use screepy_core::i18n::EN;
    use screepy_core::scroll::stitch::Step;
    use screepy_core::scroll::work::Update;

    use super::*;

    #[test]
    fn the_window_has_room_for_the_longest_status() {
        let theme = Theme::resolve(&Config::default(), true);
        let bar = bar_size(&theme);
        let room = window_size(&theme, &EN, 20_000);
        assert!(room.0 > bar.0 + pill_width(EN.scroll_up, &theme));
        assert_eq!(room.1, bar.1 + 2.0 * MARGIN);
    }

    #[gpui::test]
    fn buttons_and_keys_finish_or_cancel(cx: &mut TestAppContext) {
        let theme = Rc::new(Theme::resolve(&Config::default(), true));
        let log = Rc::new(RefCell::new(Vec::new()));
        let seen = log.clone();
        let on_act: OnAct = Rc::new(move |act, _| seen.borrow_mut().push(act));
        let for_view = theme.clone();
        let (view, cx) =
            cx.add_window_view(|window, cx| ControlView::new(for_view, &EN, on_act, window, cx));
        cx.run_until_parked();
        let m = &theme.m;
        let y = MARGIN + 1.0 + m.bar_pad + BAR_H.max(m.btn) / 2.0;
        let first = MARGIN + 1.0 + m.bar_pad + m.btn + m.group_gap;
        let at = |n: f64| {
            gpui::point(
                gpui::px((first + n * (m.btn + m.gap) + m.btn / 2.0) as f32),
                gpui::px(y as f32),
            )
        };
        cx.simulate_click(at(0.0), Modifiers::default());
        assert!(log.borrow().is_empty(), "the state icon does nothing");
        cx.simulate_click(at(1.0), Modifiers::default());
        cx.simulate_click(at(2.0), Modifiers::default());
        assert_eq!(*log.borrow(), [Act::Finish, Act::Cancel]);
        log.borrow_mut().clear();
        cx.simulate_keystrokes("enter");
        cx.simulate_keystrokes("escape");
        assert_eq!(*log.borrow(), [Act::Finish, Act::Cancel]);

        let mut panel = Panel::default();
        panel.begin();
        panel.on(&Update::Frame {
            rows: 300,
            preview: None,
        });
        panel.on(&Update::State(Step::Lost));
        view.update(cx, |v, cx| {
            v.set(panel, cx);
            v.set_preview(RgbaImage::new(40, 120), cx);
        });
        cx.run_until_parked();
        assert!(view.read_with(cx, |v, _| v.panel().lost() && v.has_preview()));
        panel.finish();
        view.update(cx, |v, cx| v.set(panel, cx));
        cx.run_until_parked();
        log.borrow_mut().clear();
        cx.simulate_click(at(1.0), Modifiers::default());
        cx.simulate_click(at(2.0), Modifiers::default());
        cx.simulate_keystrokes("enter");
        cx.simulate_keystrokes("escape");
        assert!(log.borrow().is_empty(), "nothing can be done while saving");
    }

    #[gpui::test]
    fn the_outline_turns_hot_when_the_track_is_lost(cx: &mut TestAppContext) {
        let theme = Rc::new(Theme::resolve(&Config::default(), true));
        let (view, cx) = cx
            .add_window_view(|_, _| OutlineView::new(Rect::new(100.0, 100.0, 400.0, 600.0), theme));
        cx.run_until_parked();
        view.update(cx, |v, cx| v.set_lost(true, cx));
        cx.run_until_parked();
        assert!(view.read_with(cx, |v, _| v.lost()));
    }
}
