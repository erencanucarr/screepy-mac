use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    App, Bounds, Context, DispatchPhase, FocusHandle, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels,
    Render, RenderImage, ScrollDelta, ScrollEvent, StatefulInteractiveElement, Styled, Window,
    WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions, canvas, div, img, point,
    size,
};
use screepy_core::geom::{Point, Rect};
use screepy_core::i18n::Strings;
use screepy_core::pins::model::{Act, BADGE, Cmd, Pin};
use screepy_core::theme::Theme;

use super::style::{color, px};
use super::widgets::{self, Tone, ToolButton};

const FLASH_MS: u64 = 420;
const MOVE_SLOP: f64 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PinEvent {
    Changed,
    Run(Cmd),
    Menu,
    Moved,
}

pub type OnPin = Rc<dyn Fn(u64, PinEvent, &mut App)>;

pub fn options(display: gpui::DisplayId, screen: &Rect, rect: &Rect) -> WindowOptions {
    let origin = point(px(rect.x - screen.x), px(rect.y - screen.y));
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            origin,
            size(px(rect.w), px(rect.h)),
        ))),
        display_id: Some(display),
        titlebar: None,
        window_background: WindowBackgroundAppearance::Transparent,
        focus: false,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: true,
        is_resizable: false,
        is_minimizable: false,
        ..Default::default()
    }
}

pub struct PinView {
    uid: u64,
    pin: Pin,
    frames: Vec<(Arc<RenderImage>, u32)>,
    index: usize,
    hovered: bool,
    grab: Option<f64>,
    held: Option<Point>,
    moves: u32,
    flash: u64,
    flashing: bool,
    theme: Rc<Theme>,
    t: &'static Strings,
    on_event: OnPin,
    focus: FocusHandle,
}

fn spot(position: gpui::Point<Pixels>) -> Point {
    Point::new(
        f64::from(f32::from(position.x)),
        f64::from(f32::from(position.y)),
    )
}

impl PinView {
    pub fn new(
        uid: u64,
        pin: Pin,
        frames: Vec<(Arc<RenderImage>, u32)>,
        (theme, t): (Rc<Theme>, &'static Strings),
        on_event: OnPin,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PinView {
        cx.observe_window_bounds(window, |this, _, cx| this.send(PinEvent::Moved, cx))
            .detach();
        if frames.len() > 1 {
            cx.spawn(async move |this, cx| {
                loop {
                    let Ok(delay) = this.update(cx, |view, _| view.frames[view.index].1) else {
                        return;
                    };
                    cx.background_executor()
                        .timer(Duration::from_millis(u64::from(delay.max(20))))
                        .await;
                    let moved = this.update(cx, |view, cx| {
                        view.index = (view.index + 1) % view.frames.len();
                        cx.notify();
                    });
                    if moved.is_err() {
                        return;
                    }
                }
            })
            .detach();
        }
        PinView {
            uid,
            pin,
            frames,
            index: 0,
            hovered: false,
            grab: None,
            held: None,
            moves: 0,
            flash: 0,
            flashing: false,
            theme,
            t,
            on_event,
            focus: cx.focus_handle(),
        }
    }

    pub fn pin(&self) -> &Pin {
        &self.pin
    }

    pub fn pin_mut(&mut self) -> &mut Pin {
        &mut self.pin
    }

    pub fn moves(&self) -> u32 {
        self.moves
    }

    pub fn frame(&self) -> usize {
        self.index
    }

    pub fn flash(&mut self, cx: &mut Context<Self>) {
        self.flash += 1;
        self.flashing = true;
        let ticket = self.flash;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(FLASH_MS))
                .await;
            let _ = this.update(cx, |view, cx| {
                if view.flash == ticket {
                    view.flashing = false;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn send(&self, event: PinEvent, cx: &mut Context<Self>) {
        let (uid, on_event) = (self.uid, self.on_event.clone());
        cx.defer(move |cx| on_event(uid, event, cx));
    }

    fn act(&mut self, act: Act, cx: &mut Context<Self>) {
        match act {
            Act::None => return,
            Act::Changed => self.send(PinEvent::Changed, cx),
            Act::Run(cmd) => self.send(PinEvent::Run(cmd), cx),
        }
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let stroke = &event.keystroke;
        let command = stroke.modifiers.platform || stroke.modifiers.control;
        let act = self.pin.key(super::shortcut_key(stroke), command);
        if act != Act::None {
            cx.stop_propagation();
        }
        self.act(act, cx);
    }

    fn scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.pin.through() {
            return;
        }
        let (dx, dy) = match event.delta {
            ScrollDelta::Pixels(p) => (f32::from(p.x) / 10.0, f32::from(p.y) / 10.0),
            ScrollDelta::Lines(l) => (l.x, l.y),
        };
        // macOS turns a vertical wheel into a horizontal one while Shift is held.
        let d = f64::from(if event.modifiers.shift && dy == 0.0 {
            dx
        } else {
            dy
        });
        if d == 0.0 {
            return;
        }
        if event.modifiers.shift {
            self.pin.fade(d * 0.05);
        } else {
            self.pin.zoom(1.1f64.powf(d), spot(event.position));
        }
        self.act(Act::Changed, cx);
    }

    fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        if self.pin.through() {
            return;
        }
        let at = spot(event.position);
        if self.pin.on_corner(at) {
            self.grab = Some(self.pin.rect().w - at.x);
        } else {
            self.held = Some(at);
        }
        cx.notify();
    }
}

impl Render for PinView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme.clone();
        let t = theme.as_ref();
        let through = self.pin.through();
        let radius = t.m.radius;
        let edge = if self.hovered && !through {
            t.c("accent").with_alpha(0.6)
        } else {
            t.c("thumbEdge")
        };
        let mut root = div()
            .id("pin")
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .rounded(px(radius))
            .overflow_hidden()
            .bg(color(t.c("ground")))
            .border_1()
            .border_color(color(edge))
            .on_key_down(cx.listener(Self::key))
            .on_scroll(cx.listener(Self::scroll))
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                this.hovered = *hovered;
                cx.notify();
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| {
                    if !this.pin.through() {
                        this.send(PinEvent::Menu, cx);
                    }
                }),
            );
        if let Some((frame, _)) = self.frames.get(self.index) {
            root = root.child(img(frame.clone()).size_full());
        }
        if self.flashing {
            root = root.child(
                div()
                    .absolute()
                    .inset_0()
                    .bg(color(t.c("handle").with_alpha(0.3))),
            );
        }
        if through || (self.hovered && self.pin.has_badge()) {
            let (icon, tip, keys, tone, cmd) = if through {
                ("pin", self.t.menu.through, "T", Tone::Accent, Cmd::Through)
            } else {
                ("close", self.t.menu.close, "Esc", Tone::Danger, Cmd::Close)
            };
            let button = widgets::tool_button(
                &ToolButton {
                    id: "pin-badge".into(),
                    icon,
                    label: "",
                    tip,
                    keys,
                    active: through,
                    wide: false,
                    tone,
                    disabled: false,
                },
                &theme,
                cx.listener(move |this, _, _, cx| this.send(PinEvent::Run(cmd), cx)),
            );
            root = root.child(
                div()
                    .absolute()
                    .top_0()
                    .right_0()
                    .w(px(BADGE))
                    .h(px(BADGE))
                    .flex()
                    .items_center()
                    .justify_center()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .rounded(px(t.m.btn_radius))
                            .bg(color(t.c("bar")))
                            .child(button),
                    ),
            );
        }
        let view = cx.entity();
        root.child(
            canvas(
                |_, _, _| (),
                move |_, (), window, _| {
                    window.on_mouse_event({
                        let view = view.clone();
                        move |event: &MouseMoveEvent, phase, window, cx| {
                            if phase != DispatchPhase::Bubble {
                                return;
                            }
                            view.update(cx, |this, cx| {
                                let pressed = event.pressed_button == Some(MouseButton::Left);
                                // The window move starts with the drag, not with the press:
                                // AppKit's drag loop swallows the mouse-up of a plain click.
                                if let Some(from) = this.held {
                                    let at = spot(event.position);
                                    if !pressed {
                                        this.held = None;
                                    } else if (at.x - from.x).hypot(at.y - from.y) >= MOVE_SLOP {
                                        this.held = None;
                                        this.moves += 1;
                                        if !cfg!(test) {
                                            window.start_window_move();
                                        }
                                    }
                                    return;
                                }
                                let Some(grab) = this.grab else { return };
                                if !pressed {
                                    this.grab = None;
                                    return;
                                }
                                this.pin.resize_to(spot(event.position).x + grab);
                                this.act(Act::Changed, cx);
                            });
                        }
                    });
                    window.on_mouse_event({
                        let view = view.clone();
                        move |_: &MouseUpEvent, phase, _, cx| {
                            if phase == DispatchPhase::Bubble {
                                view.update(cx, |this, _| {
                                    this.grab = None;
                                    this.held = None;
                                });
                            }
                        }
                    });
                },
            )
            .absolute()
            .size_full(),
        )
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use std::cell::RefCell;

    use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext};
    use image::{Frame, RgbaImage};
    use screepy_core::config::Config;
    use screepy_core::i18n::EN;

    use super::*;

    type Log = Rc<RefCell<Vec<PinEvent>>>;

    fn open(
        frames: usize,
        cx: &mut TestAppContext,
    ) -> (Entity<PinView>, Log, &mut VisualTestContext) {
        let log: Log = Rc::new(RefCell::new(Vec::new()));
        let seen = log.clone();
        let on_event: OnPin = Rc::new(move |_, event, _| seen.borrow_mut().push(event));
        let theme = Rc::new(Theme::resolve(&Config::default(), true));
        let screen = Rect::new(0.0, 0.0, 1920.0, 1080.0);
        let pin = Pin::new(
            (800, 600),
            2.0,
            screen,
            Some(Rect::new(100.0, 100.0, 400.0, 300.0)),
        );
        let frames = (0..frames)
            .map(|_| {
                let image = RenderImage::new(vec![Frame::new(RgbaImage::new(8, 6))]);
                (Arc::new(image), 40)
            })
            .collect();
        let (view, cx) = cx.add_window_view(|window, cx| {
            PinView::new(7, pin, frames, (theme, &EN), on_event, window, cx)
        });
        cx.run_until_parked();
        (view, log, cx)
    }

    #[gpui::test]
    fn keys_scroll_and_the_corner_change_the_pin(cx: &mut TestAppContext) {
        let (view, log, cx) = open(1, cx);
        let none = Modifiers::default();
        let at = point(gpui::px(50.0), gpui::px(50.0));
        let corner = point(gpui::px(395.0), gpui::px(295.0));
        cx.simulate_mouse_down(corner, MouseButton::Left, none);
        cx.simulate_mouse_move(
            point(gpui::px(195.0), gpui::px(295.0)),
            MouseButton::Left,
            none,
        );
        cx.simulate_mouse_up(corner, MouseButton::Left, none);
        assert_eq!(view.read_with(cx, |v, _| v.pin().rect().w), 200.0);
        assert_eq!(log.borrow_mut().split_off(0), [PinEvent::Changed]);
        cx.simulate_keystrokes("]");
        cx.simulate_keystrokes("[");
        assert_eq!(view.read_with(cx, |v, _| v.pin().opacity()), 0.9);
        cx.simulate_keystrokes("cmd-c");
        cx.simulate_keystrokes("t");
        cx.simulate_keystrokes("escape");
        assert_eq!(
            log.borrow_mut().split_off(0),
            [
                PinEvent::Changed,
                PinEvent::Changed,
                PinEvent::Run(Cmd::Copy),
                PinEvent::Run(Cmd::Through),
                PinEvent::Run(Cmd::Close)
            ]
        );
        cx.simulate_event(ScrollEvent {
            position: at,
            delta: ScrollDelta::Lines(point(0.0, 1.0)),
            ..Default::default()
        });
        assert!(view.read_with(cx, |v, _| v.pin().scale()) > 0.5);
        assert_eq!(log.borrow_mut().pop(), Some(PinEvent::Changed));
        cx.simulate_mouse_down(at, MouseButton::Right, none);
        assert_eq!(log.borrow_mut().pop(), Some(PinEvent::Menu));
    }

    #[gpui::test]
    fn a_click_does_not_start_a_window_move_but_a_drag_does(cx: &mut TestAppContext) {
        let (view, log, cx) = open(1, cx);
        let none = Modifiers::default();
        let at = point(gpui::px(50.0), gpui::px(50.0));
        cx.simulate_mouse_down(at, MouseButton::Left, none);
        cx.simulate_mouse_up(at, MouseButton::Left, none);
        assert_eq!(view.read_with(cx, |v, _| v.moves()), 0);
        cx.simulate_mouse_down(at, MouseButton::Left, none);
        cx.simulate_mouse_move(
            point(gpui::px(51.0), gpui::px(50.0)),
            MouseButton::Left,
            none,
        );
        assert_eq!(view.read_with(cx, |v, _| v.moves()), 0, "inside the slop");
        cx.simulate_mouse_move(
            point(gpui::px(60.0), gpui::px(50.0)),
            MouseButton::Left,
            none,
        );
        cx.simulate_mouse_move(
            point(gpui::px(90.0), gpui::px(50.0)),
            MouseButton::Left,
            none,
        );
        assert_eq!(view.read_with(cx, |v, _| v.moves()), 1);
        cx.simulate_mouse_up(at, MouseButton::Left, none);
        assert_eq!(view.read_with(cx, |v, _| v.pin().rect().w), 400.0);
        assert!(log.borrow().iter().all(|e| *e != PinEvent::Changed));
    }

    #[gpui::test]
    fn animated_pins_step_through_their_frames(cx: &mut TestAppContext) {
        let (view, _, cx) = open(3, cx);
        assert_eq!(view.read_with(cx, |v, _| v.frame()), 0);
        cx.executor().advance_clock(Duration::from_millis(45));
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |v, _| v.frame()), 1);
        cx.executor().advance_clock(Duration::from_millis(90));
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |v, _| v.frame()), 0);
    }
}
