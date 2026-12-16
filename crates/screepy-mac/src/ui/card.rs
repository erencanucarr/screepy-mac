use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    App, Bounds, Context, DispatchPhase, FontWeight, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Render, RenderImage,
    SharedString, StatefulInteractiveElement, Styled, Window, WindowBackgroundAppearance,
    WindowBounds, WindowKind, WindowOptions, canvas, div, img, point, size,
};
use image::{Frame, RgbaImage};
use screepy_core::geom::Point;
use screepy_core::i18n::Strings;
use screepy_core::result_card::{self as rules, Act, EDGE_GAP, Gesture, INFO_W, PAD};
use screepy_core::shot::{ResultKind, ShotResult};
use screepy_core::theme::Theme;

use super::style::{color, px, shadow};
use super::widgets::{self, Tone, ToolButton};

const MARGIN: f64 = 16.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardAct {
    Open,
    Copy,
    Pin,
    Reveal,
    Trash,
    Dismiss,
    DragOut,
}

pub type OnAct = Rc<dyn Fn(CardAct, &mut App)>;

pub fn render_image(mut image: RgbaImage) -> Arc<RenderImage> {
    for pixel in image.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Arc::new(RenderImage::new(vec![Frame::new(image)]))
}

pub struct Thumb {
    pub image: Arc<RenderImage>,
    pub size: (f64, f64),
}

pub struct CardView {
    result: ShotResult,
    thumb: Option<Thumb>,
    theme: Rc<Theme>,
    t: &'static Strings,
    gesture: Gesture,
    copied: u64,
    showing_copied: bool,
    armed: u64,
    on_act: OnAct,
}

pub fn window_size(result: &ShotResult, thumb: Option<&Thumb>, theme: &Theme) -> (f64, f64) {
    let (w, h) = rules::room(result, thumb.map_or((0.0, 0.0), |t| t.size), theme.m.btn);
    (w + EDGE_GAP + MARGIN, h + EDGE_GAP + MARGIN)
}

pub fn options(display: gpui::DisplayId, area: Bounds<Pixels>, room: (f64, f64)) -> WindowOptions {
    let (w, h) = (px(room.0), px(room.1));
    let origin = point(
        area.origin.x + area.size.width - w,
        area.origin.y + area.size.height - h,
    );
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(origin, size(w, h)))),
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

impl CardView {
    pub fn new(
        result: ShotResult,
        thumb: Option<Thumb>,
        theme: Rc<Theme>,
        t: &'static Strings,
        on_act: OnAct,
        cx: &mut Context<Self>,
    ) -> CardView {
        let mut view = CardView {
            gesture: Gesture::new(&result),
            result,
            thumb,
            theme,
            t,
            copied: 0,
            showing_copied: false,
            armed: 0,
            on_act,
        };
        view.arm(cx);
        view
    }

    pub fn result(&self) -> &ShotResult {
        &self.result
    }

    pub fn waits(&self) -> bool {
        self.gesture.waits()
    }

    pub fn arm(&mut self, cx: &mut Context<Self>) {
        self.armed += 1;
        if self.gesture.waits() {
            return;
        }
        let ticket = self.armed;
        let wait = Duration::from_millis(u64::from(rules::wait_ms(self.result.kind)));
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |view, cx| {
                if view.armed == ticket && !view.gesture.waits() {
                    view.send(CardAct::Dismiss, cx);
                }
            });
        })
        .detach();
    }

    /// The pointer is outside the card window. GPUI misses the hover end when the pointer
    /// leaves in one move without crossing the window's margin, and the card would wait.
    pub fn pointer_left(&mut self, cx: &mut Context<Self>) {
        if !self.gesture.hovered || self.gesture.pressed() {
            return;
        }
        self.gesture.hovered = false;
        self.arm(cx);
        cx.notify();
    }

    pub fn drag_ended(&mut self, cx: &mut Context<Self>) {
        self.gesture.reset();
        self.gesture.hovered = false;
        self.arm(cx);
        cx.notify();
    }

    fn send(&self, act: CardAct, cx: &mut Context<Self>) {
        let on_act = self.on_act.clone();
        cx.defer(move |cx| on_act(act, cx));
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        self.send(CardAct::Copy, cx);
        self.copied += 1;
        self.showing_copied = true;
        let ticket = self.copied;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(u64::from(rules::COPIED_MS)))
                .await;
            let _ = this.update(cx, |view, cx| {
                if view.copied == ticket {
                    view.showing_copied = false;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn pointer(&mut self, act: Act, cx: &mut Context<Self>) {
        match act {
            Act::None => return,
            Act::Moved => self.arm(cx),
            Act::DragOut => {
                self.armed += 1;
                self.send(CardAct::DragOut, cx);
            }
            Act::Activate => {
                let media = !matches!(self.result.kind, ResultKind::Text | ResultKind::Qr);
                self.send(
                    if media {
                        CardAct::Open
                    } else {
                        CardAct::Dismiss
                    },
                    cx,
                );
            }
            Act::Dismiss => self.send(CardAct::Dismiss, cx),
            Act::Delete => self.send(CardAct::Trash, cx),
        }
        cx.notify();
    }

    fn button(
        &self,
        icon: &'static str,
        tip: &str,
        tone: Tone,
        cx: &mut Context<Self>,
        on: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> gpui::Stateful<gpui::Div> {
        widgets::tool_button(
            &ToolButton {
                id: format!("card-{icon}").into(),
                icon,
                label: "",
                tip,
                keys: "",
                active: false,
                wide: false,
                tone,
                disabled: false,
            },
            &self.theme,
            cx.listener(move |this, _, _, cx| on(this, cx)),
        )
    }
}

fn spot(position: gpui::Point<Pixels>) -> Point {
    Point::new(
        f64::from(f32::from(position.x)),
        f64::from(f32::from(position.y)),
    )
}

impl Render for CardView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme.clone();
        let t = theme.as_ref();
        let words = self.t;
        let r = &self.result;
        let media = rules::is_media(r.kind);
        let doom = self.gesture.doom();
        let radius = t.m.radius_lg - 2.0;

        let mut frame = div()
            .id("card")
            .relative()
            .left(px(self.gesture.dx))
            .top(px(self.gesture.dy))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .p(px(PAD))
            .rounded(px(12.0))
            .bg(color(t.c("raised")))
            .border_1()
            .border_color(color(t.c("edge")))
            .shadow(shadow(t, 1.0))
            .opacity(self.gesture.opacity() as f32)
            .font_family(SharedString::from(t.family.clone()))
            .text_size(px(t.m.size))
            .cursor_pointer()
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                this.gesture.hovered = *hovered;
                this.arm(cx);
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    this.gesture.press(spot(event.position));
                    this.arm(cx);
                }),
            );

        if let Some(thumb) = &self.thumb {
            let hovered = self.gesture.hovered;
            let mut picture = div()
                .relative()
                .w(px(thumb.size.0))
                .h(px(thumb.size.1))
                .mx_auto()
                .rounded(px(radius))
                .overflow_hidden()
                .bg(color(t.c("ground")))
                .border_1()
                .border_color(color(if hovered {
                    t.c("accent").with_alpha(0.6)
                } else {
                    t.c("thumbEdge")
                }))
                .child(
                    img(thumb.image.clone())
                        .w(px(thumb.size.0))
                        .h(px(thumb.size.1)),
                );
            if doom > 0.0 {
                picture = picture.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(color(t.c("hot").with_alpha((doom * 0.55) as f32)))
                        .text_color(color(t.c("bright").with_alpha(doom as f32)))
                        .text_size(px(t.m.size + 2.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(SharedString::from(words.tip("trash"))),
                );
            }
            frame = frame.child(picture);
        }

        let width = self
            .thumb
            .as_ref()
            .map_or(INFO_W, |th| th.size.0.max(INFO_W));
        let mut info = div().flex().flex_col().gap(px(6.0)).w(px(width)).child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .px(px(4.0))
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(color(t.c("bright")))
                        .child(SharedString::from(r.dims.clone())),
                )
                .child(
                    div()
                        .text_color(color(t.c("dim")))
                        .child(SharedString::from(r.what.clone())),
                ),
        );
        if rules::shows_body(r) {
            info = info.child(
                div()
                    .px(px(4.0))
                    .font_family(SharedString::from(t.mono.clone()))
                    .text_size(px(11.0))
                    .text_color(color(t.c("text")))
                    .line_clamp(4)
                    .child(SharedString::from(r.body.clone())),
            );
        }
        info = info.child(
            div()
                .px(px(4.0))
                .text_size(px(11.0))
                .text_color(color(t.c(if r.empty { "hot" } else { "dim" })))
                .child(SharedString::from(rules::status(r.kind, r.empty, words))),
        );

        let mut buttons = div()
            .flex()
            .items_center()
            .gap(px(t.m.gap))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        if media {
            let mut group = widgets::group(t).child(self.button(
                "open",
                words.tip("open"),
                Tone::Plain,
                cx,
                |v, cx| {
                    v.send(CardAct::Open, cx);
                },
            ));
            group = if self.showing_copied {
                group.child(self.button("check", words.copied, Tone::Accent, cx, Self::copy))
            } else {
                group.child(self.button("copy", words.tip("copy"), Tone::Plain, cx, Self::copy))
            };
            if rules::is_pinnable(r.kind) {
                group =
                    group.child(
                        self.button("pin", words.tip("pin"), Tone::Plain, cx, |v, cx| {
                            v.send(CardAct::Pin, cx);
                        }),
                    );
            }
            group = group
                .child(
                    self.button("folder", words.tip("folder"), Tone::Plain, cx, |v, cx| {
                        v.send(CardAct::Reveal, cx);
                    }),
                )
                .child(
                    self.button("trash", words.tip("trash"), Tone::Danger, cx, |v, cx| {
                        v.send(CardAct::Trash, cx);
                    }),
                );
            buttons = buttons.child(group).child(widgets::separator(t));
        }
        buttons = buttons.child(widgets::group(t).child(self.button(
            "close",
            words.tip("dismiss"),
            Tone::Plain,
            cx,
            |v, cx| v.send(CardAct::Dismiss, cx),
        )));
        frame = frame.child(info.child(buttons));

        let view = cx.entity();
        let tracker = canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                window.on_mouse_event({
                    let view = view.clone();
                    move |event: &MouseMoveEvent, phase, _, cx| {
                        if phase != DispatchPhase::Bubble
                            || event.pressed_button != Some(MouseButton::Left)
                        {
                            return;
                        }
                        view.update(cx, |this, cx| {
                            let act = this.gesture.drag(spot(event.position));
                            this.pointer(act, cx);
                        });
                    }
                });
                window.on_mouse_event({
                    let view = view.clone();
                    move |event: &MouseUpEvent, phase, _, cx| {
                        if phase != DispatchPhase::Bubble || event.button != MouseButton::Left {
                            return;
                        }
                        view.update(cx, |this, cx| {
                            let act = this.gesture.release();
                            this.pointer(act, cx);
                        });
                    }
                });
            },
        )
        .absolute()
        .size_full();

        div()
            .size_full()
            .flex()
            .items_end()
            .justify_end()
            .pr(px(EDGE_GAP))
            .pb(px(EDGE_GAP))
            .child(tracker)
            .child(frame)
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use std::cell::RefCell;

    use gpui::{Modifiers, TestAppContext, VisualTestContext};
    use screepy_core::config::Config;
    use screepy_core::i18n::EN;

    use super::*;

    type Log = Rc<RefCell<Vec<CardAct>>>;

    fn photo() -> ShotResult {
        let mut r = ShotResult::new(ResultKind::Photo);
        r.file = Some("/tmp/screepy-card-test.png".into());
        r.dims = "40 × 30".into();
        r.what = "Region".into();
        r
    }

    fn open(result: ShotResult, cx: &mut TestAppContext) -> (Log, &mut VisualTestContext) {
        let log: Log = Rc::new(RefCell::new(Vec::new()));
        let seen = log.clone();
        let on_act: OnAct = Rc::new(move |act, _| seen.borrow_mut().push(act));
        let theme = Rc::new(Theme::resolve(&Config::default(), true));
        let thumb = Thumb {
            image: render_image(RgbaImage::new(40, 30)),
            size: (300.0, 172.0),
        };
        let (_, cx) =
            cx.add_window_view(|_, cx| CardView::new(result, Some(thumb), theme, &EN, on_act, cx));
        cx.run_until_parked();
        (log, cx)
    }

    fn centre(cx: &mut VisualTestContext) -> gpui::Point<Pixels> {
        let area = cx.update(|window, _| window.viewport_size());
        point(
            area.width - gpui::px(EDGE_GAP as f32 + 150.0),
            area.height - gpui::px(EDGE_GAP as f32 + 150.0),
        )
    }

    #[gpui::test]
    fn the_card_leaves_by_itself(cx: &mut TestAppContext) {
        let (log, cx) = open(photo(), cx);
        cx.executor()
            .advance_clock(Duration::from_millis(u64::from(rules::MEDIA_MS) - 100));
        cx.run_until_parked();
        assert!(log.borrow().is_empty());
        cx.executor().advance_clock(Duration::from_millis(200));
        cx.run_until_parked();
        assert_eq!(*log.borrow(), [CardAct::Dismiss]);
    }

    #[gpui::test]
    fn a_click_opens_and_swipes_dismiss_or_delete(cx: &mut TestAppContext) {
        let (log, cx) = open(photo(), cx);
        let at = centre(cx);
        let none = Modifiers::default();
        cx.simulate_mouse_down(at, MouseButton::Left, none);
        cx.simulate_mouse_up(at, MouseButton::Left, none);
        assert_eq!(log.borrow_mut().pop(), Some(CardAct::Open));
        cx.simulate_mouse_down(at, MouseButton::Left, none);
        cx.simulate_mouse_move(
            at + point(gpui::px(120.0), gpui::px(0.0)),
            MouseButton::Left,
            none,
        );
        cx.simulate_mouse_up(
            at + point(gpui::px(120.0), gpui::px(0.0)),
            MouseButton::Left,
            none,
        );
        assert_eq!(log.borrow_mut().pop(), Some(CardAct::Dismiss));
        cx.simulate_mouse_down(at, MouseButton::Left, none);
        cx.simulate_mouse_move(
            at + point(gpui::px(0.0), gpui::px(100.0)),
            MouseButton::Left,
            none,
        );
        cx.simulate_mouse_up(
            at + point(gpui::px(0.0), gpui::px(100.0)),
            MouseButton::Left,
            none,
        );
        assert_eq!(log.borrow_mut().pop(), Some(CardAct::Trash));
        cx.simulate_mouse_down(at, MouseButton::Left, none);
        cx.simulate_mouse_move(
            at - point(gpui::px(0.0), gpui::px(60.0)),
            MouseButton::Left,
            none,
        );
        assert_eq!(log.borrow_mut().pop(), Some(CardAct::DragOut));
        assert!(log.borrow().is_empty());
    }
}
