use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, App, ClickEvent, Context, DispatchPhase, DisplayId, Div,
    FocusHandle, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ObjectFit, ParentElement, Pixels, Render,
    RenderImage, ScrollHandle, SharedString, Stateful, StatefulInteractiveElement, Styled,
    StyledImage, Subscription, Window, WindowBackgroundAppearance, WindowBounds, WindowKind,
    WindowOptions, canvas, div, ease_in_out, img, point, svg,
};
use screepy_core::config::Position;
use screepy_core::editor::text::measure;
use screepy_core::geom::{Point, Rect};
use screepy_core::history::panel::{
    self, Act, GAP, ICON, Item, MenuCmd, MenuItem, Model, Mods, Outcome, PAD, RADIUS, RISE,
};
use screepy_core::history::resize::{self, Edge, Size};
use screepy_core::history::{self, Filter, THUMB_DENSITY, time};
use screepy_core::i18n::Strings;
use screepy_core::result_card::COPIED_MS;
use screepy_core::theme::Theme;
use screepy_core::ui::anim::out_cubic;

use super::assets;
use super::overlay::cursor_style;
use super::style::{bounds, color, px, shadow};
use super::widgets;
use crate::fonts;

const HEADER: f64 = 46.0;
const FOOTER: f64 = 30.0;
const FOOTER_COLUMN: f64 = 46.0;
const CARD_FOOT: f64 = 32.0;
const CARD_SPACE: f64 = 6.0;
const STRIP_TOP: f64 = 6.0;
const CARD_RADIUS: f64 = 10.0;
const TOOL: f64 = 24.0;
const GRIP: f64 = 10.0;
const GRIP_MARK: (f64, f64) = (44.0, 6.0);
const TITLE_GAP: f64 = 8.0;
const BAR_GAP: f64 = 12.0;
const BAR_GAP_COLUMN: f64 = 8.0;
const BUTTON_GAP: f64 = 6.0;
const BUTTON_PAD: f64 = 14.0;
const BUTTON_PAD_COLUMN: f64 = 10.0;
const PILL_GAP: f64 = 5.0;
const PILL_PAD: f64 = 10.0;
const PILL_PAD_COLUMN: f64 = 4.0;
const FILTER_KEYS: [&str; 4] = ["⌘1", "⌘2", "⌘3", "⌘4"];
const FOOT_PAD: f64 = 2.0;
const BADGE_INSET: f64 = 6.0;
const BADGE_PAD: f64 = 6.0;
const BADGE_GAP: f64 = 4.0;
const BADGE_ICON: f64 = 12.0;
const BADGE_LONGEST: &str = "88:88";
const ICON_INSET: f64 = 5.0;
const RESTORE_PAD: f64 = 9.0;
const RESTORE_GAP: f64 = 5.0;
const RESTORE_SMALL: f64 = 26.0;
const RESTORE_HIGH: f64 = 24.0;
const RESTORE_INSET: f64 = 6.0;
const RESTORE_KEY: &str = "↩";
const LABEL_SLACK: f64 = 2.0;

#[derive(Clone, Debug, PartialEq)]
pub enum Signal {
    Act(Act),
    Menu(Vec<MenuItem>),
    Frame(Rect),
    Sized(Option<Size>),
    Sharpen {
        wants: Vec<(String, u32)>,
        density: f64,
    },
    Restyle,
    Left,
    Close,
}

pub type OnSignal = Rc<dyn Fn(Signal, &mut App)>;
pub type Pointer = Rc<dyn Fn() -> Option<Point>>;

pub struct Picture {
    pub image: Arc<RenderImage>,
    pub pixels: (u32, u32),
}

pub struct Sharp {
    pub image: Option<Arc<RenderImage>>,
    pub wide: u32,
    pub density: f64,
}

pub type Pictures = HashMap<String, Picture>;
pub type Icons = HashMap<String, Arc<RenderImage>>;

pub struct Setup {
    pub items: Vec<Item>,
    pub pictures: Pictures,
    pub icons: Icons,
    pub hours: u32,
    pub position: Position,
    pub visible: Rect,
    pub frame: Rect,
    pub pointer: Pointer,
    pub now: i64,
    pub theme: Rc<Theme>,
    pub t: &'static Strings,
    pub on: OnSignal,
}

#[derive(Clone, Copy)]
struct Grab {
    edge: Edge,
    from: Size,
    at: Point,
}

pub fn options(display: DisplayId, frame: &Rect) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds(frame))),
        display_id: Some(display),
        titlebar: None,
        window_background: WindowBackgroundAppearance::Blurred,
        focus: true,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        ..Default::default()
    }
}

pub struct HistoryView {
    model: Model,
    pictures: Pictures,
    sharp: HashMap<String, Sharp>,
    asked: HashMap<String, f64>,
    icons: Icons,
    theme: Rc<Theme>,
    t: &'static Strings,
    hours: u32,
    position: Position,
    visible: Rect,
    frame: Rect,
    pointer: Pointer,
    editing: bool,
    heard: bool,
    grab: Option<Grab>,
    now: i64,
    focus: FocusHandle,
    strip: ScrollHandle,
    hovered: Option<String>,
    leaving: Option<String>,
    copied: Option<String>,
    copies: u64,
    menu_for: Option<String>,
    round: u64,
    frosted: bool,
    seen_active: bool,
    on: OnSignal,
    _watch: [Subscription; 2],
}

fn millis(ms: u32) -> Duration {
    Duration::from_millis(u64::from(ms))
}

fn name(text: String) -> SharedString {
    SharedString::from(text)
}

fn side(v: Pixels) -> f64 {
    f64::from(f32::from(v))
}

fn inked(text: &str, size: f64) -> f64 {
    measure(fonts::INTER_SEMIBOLD, text, size).0
}

fn restore_width(label: &str, size: f64) -> f64 {
    2.0 * RESTORE_PAD + inked(label, size) + RESTORE_GAP + inked(RESTORE_KEY, size)
}

fn badge_width(text: &str, size: f64) -> f64 {
    2.0 * BADGE_PAD + BADGE_ICON + BADGE_GAP + inked(text, size)
}

fn restore_right() -> f64 {
    ICON_INSET + ICON + ICON_INSET
}

fn restore_room(theme: &Theme, card: f64) -> f64 {
    let badge = BADGE_INSET + badge_width(BADGE_LONGEST, theme.m.size_sm) + BADGE_GAP;
    card - badge - restore_right()
}

fn restore_spelled(theme: &Theme, label: &str, card: f64) -> bool {
    restore_width(label, theme.m.size_sm) + LABEL_SLACK <= restore_room(theme, card)
}

impl HistoryView {
    pub fn new(setup: Setup, window: &mut Window, cx: &mut Context<Self>) -> HistoryView {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let active = cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.seen_active = true;
            } else if this.seen_active {
                this.send(Signal::Left, cx);
            }
        });
        let appearance = cx.observe_window_appearance(window, |this, _, cx| {
            this.send(Signal::Restyle, cx);
        });
        cx.spawn(async move |this, cx| {
            loop {
                let Ok(wait) =
                    this.update(cx, |view, _| time::next_change(view.now, view.model.ats()))
                else {
                    return;
                };
                cx.background_executor()
                    .timer(Duration::from_secs(wait))
                    .await;
                let ticked = this.update(cx, |view, cx| {
                    view.now = history::now_ms().div_euclid(1000);
                    cx.notify();
                });
                if ticked.is_err() {
                    return;
                }
            }
        })
        .detach();
        HistoryView {
            model: Model::new(setup.items).upright(setup.position.upright()),
            pictures: setup.pictures,
            sharp: HashMap::new(),
            asked: HashMap::new(),
            icons: setup.icons,
            theme: setup.theme,
            t: setup.t,
            hours: setup.hours,
            position: setup.position,
            visible: setup.visible,
            frame: setup.frame,
            pointer: setup.pointer,
            editing: false,
            heard: false,
            grab: None,
            now: setup.now,
            focus,
            strip: ScrollHandle::new(),
            hovered: None,
            leaving: None,
            copied: None,
            copies: 0,
            menu_for: None,
            round: 0,
            frosted: false,
            seen_active: window.is_window_active(),
            on: setup.on,
            _watch: [active, appearance],
        }
    }

    pub fn model(&self) -> &Model {
        &self.model
    }

    pub fn editing(&self) -> bool {
        self.editing
    }

    pub fn frame(&self) -> Rect {
        self.frame
    }

    fn scale(&self) -> f64 {
        resize::scale(Size::of(&self.frame), self.position.upright())
    }

    fn ink(&self, key: &str) -> gpui::Hsla {
        color(panel::ink(&self.theme, key))
    }

    fn hush(&self, opacity: f32) -> f32 {
        panel::hush(self.theme.dark, opacity)
    }

    fn card_size(&self) -> (f64, f64) {
        resize::card(self.scale())
    }

    fn edit(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.editing == on {
            return;
        }
        self.release(cx);
        self.editing = on;
        self.hovered = None;
        cx.notify();
    }

    fn fit(&mut self, size: Size, cx: &mut Context<Self>) {
        let frame = resize::place(&self.visible, self.position, size);
        if frame != self.frame {
            self.frame = frame;
            self.send(Signal::Frame(frame), cx);
            cx.notify();
        }
    }

    fn pointer_at(&self, local: gpui::Point<Pixels>) -> Point {
        (self.pointer)().unwrap_or_else(|| {
            Point::new(self.frame.x + side(local.x), self.frame.y + side(local.y))
        })
    }

    fn grab(&mut self, edge: Edge, event: &MouseDownEvent, cx: &mut Context<Self>) {
        self.grab = Some(Grab {
            edge,
            from: Size::of(&self.frame),
            at: self.pointer_at(event.position),
        });
        cx.stop_propagation();
        cx.notify();
    }

    fn pull(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(grab) = self.grab else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            self.release(cx);
            return;
        }
        let at = self.pointer_at(event.position);
        let (dx, dy) = (at.x - grab.at.x, at.y - grab.at.y);
        let size = resize::drag(grab.from, grab.edge, self.position, dx, dy);
        self.fit(
            resize::clamp(size, &self.visible, self.position.upright()),
            cx,
        );
    }

    fn release(&mut self, cx: &mut Context<Self>) {
        if self.grab.take().is_some() {
            self.send(Signal::Sized(Some(Size::of(&self.frame))), cx);
            cx.notify();
        }
    }

    fn reset(&mut self, cx: &mut Context<Self>) {
        self.grab = None;
        self.fit(resize::standard(&self.visible, self.position.upright()), cx);
        self.send(Signal::Sized(None), cx);
    }

    pub fn pictured(&self) -> HashSet<String> {
        self.pictures.keys().cloned().collect()
    }

    pub fn set_frosted(&mut self, frosted: bool, cx: &mut Context<Self>) {
        self.frosted = frosted;
        cx.notify();
    }

    pub fn set_theme(&mut self, theme: Rc<Theme>, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    pub fn add_pictures(&mut self, pictures: Pictures, cx: &mut Context<Self>) {
        self.pictures.extend(pictures);
        cx.notify();
    }

    pub fn listen(&mut self, cx: &mut Context<Self>) {
        self.heard = true;
        cx.notify();
    }

    pub fn awaits(&self, id: &str) -> bool {
        self.asked.contains_key(id)
    }

    pub fn add_sharp(
        &mut self,
        id: String,
        sharp: Sharp,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(asked) = self.asked.get(&id).copied() else {
            return;
        };
        if sharp.density >= asked {
            self.asked.remove(&id);
        }
        let held = self.sharp.entry(id).or_insert(Sharp {
            image: None,
            wide: 0,
            density: THUMB_DENSITY,
        });
        held.density = held.density.max(sharp.density);
        if let Some(image) = sharp.image.filter(|_| sharp.wide > held.wide) {
            held.wide = sharp.wide;
            if let Some(old) = held.image.replace(image) {
                cx.drop_image(old, Some(window));
            }
            cx.notify();
        }
    }

    fn near(&self) -> Vec<String> {
        let shown = self.model.visible();
        let (wide, tall) = self.card_size();
        let offset = self.strip.offset();
        let end = self.strip.max_offset();
        let (at, end, extent, stride) = if self.position.upright() {
            let stride = tall + CARD_SPACE + CARD_FOOT + GAP;
            (-side(offset.y), side(end.y), self.frame.h, stride)
        } else {
            (-side(offset.x), side(end.x), self.frame.w, wide + GAP)
        };
        let at = at.clamp(0.0, end.max(0.0));
        let mut found = panel::near(at, extent, stride, shown.len()).collect::<Vec<usize>>();
        if let Some(index) = self.model.selected_index() {
            let around = index as f64 * stride - extent / 2.0;
            for index in panel::near(around, extent, stride, shown.len()) {
                if !found.contains(&index) {
                    found.push(index);
                }
            }
        }
        found
            .into_iter()
            .filter_map(|index| shown.get(index))
            .filter(|item| item.present && self.pictures.contains_key(&item.entry.id))
            .map(|item| item.entry.id.clone())
            .collect()
    }

    fn sharpen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.grab.is_some() || !self.heard {
            return;
        }
        let density = history::density(self.scale(), f64::from(window.scale_factor()));
        let near = if density > THUMB_DENSITY {
            self.near()
        } else {
            Vec::new()
        };
        let stale: Vec<String> = self
            .sharp
            .keys()
            .filter(|id| !near.contains(id))
            .cloned()
            .collect();
        for id in stale {
            if let Some(image) = self.sharp.remove(&id).and_then(|sharp| sharp.image) {
                cx.drop_image(image, Some(window));
            }
        }
        self.asked.retain(|id, _| near.contains(id));
        let mut wants = Vec::new();
        for id in near {
            let held = self.sharp.get(&id);
            let known = held
                .map_or(THUMB_DENSITY, |sharp| sharp.density)
                .max(self.asked.get(&id).copied().unwrap_or(0.0));
            if known >= density {
                continue;
            }
            let thumb = self.pictures.get(&id).map_or(0, |picture| picture.pixels.0);
            let have = held.map_or(0, |sharp| sharp.wide).max(thumb);
            self.asked.insert(id.clone(), density);
            wants.push((id, have));
        }
        if !wants.is_empty() {
            self.send(Signal::Sharpen { wants, density }, cx);
        }
    }

    pub fn refresh(
        &mut self,
        items: Vec<Item>,
        pictures: Pictures,
        icons: Icons,
        now: i64,
        cx: &mut Context<Self>,
    ) {
        let filter = self.model.filter();
        let selected = self.model.selected().map(str::to_owned);
        self.model = Model::new(items).upright(self.position.upright());
        self.model.set_filter(filter);
        if let Some(id) = selected {
            self.model.select(&id);
        }
        self.pictures.extend(pictures);
        self.icons.extend(icons);
        let model = &self.model;
        self.pictures.retain(|id, _| model.item(id).is_some());
        self.now = now;
        cx.notify();
    }

    pub fn command(&mut self, cmd: MenuCmd, cx: &mut Context<Self>) {
        if cmd == MenuCmd::Resize {
            self.edit(true, cx);
        } else if cmd == MenuCmd::Clear {
            self.apply(Outcome::Act(Act::Clear), cx);
        } else if let Some(id) = self.menu_for.clone() {
            self.run(&id, cmd, cx);
        }
    }

    fn send(&self, signal: Signal, cx: &mut Context<Self>) {
        let on = self.on.clone();
        cx.defer(move |cx| on(signal, cx));
    }

    fn reveal(&self) {
        if let Some(index) = self.model.selected_index() {
            self.strip.scroll_to_item(index);
        }
    }

    fn run(&mut self, id: &str, cmd: MenuCmd, cx: &mut Context<Self>) {
        if let Some(act) = self.model.act(id, cmd) {
            self.apply(Outcome::Act(act), cx);
        }
    }

    fn apply(&mut self, outcome: Outcome, cx: &mut Context<Self>) {
        match outcome {
            Outcome::Ignored => return,
            Outcome::Changed => self.reveal(),
            Outcome::Close => self.send(Signal::Close, cx),
            Outcome::Act(Act::Remove(id)) => self.remove(id, cx),
            Outcome::Act(Act::Clear) => {
                self.model.clear();
                self.pictures.clear();
                self.send(Signal::Act(Act::Clear), cx);
            }
            Outcome::Act(act) => {
                if let Act::Copy(id) = &act {
                    self.flash(id.clone(), cx);
                }
                self.send(Signal::Act(act), cx);
            }
        }
        cx.notify();
    }

    fn flash(&mut self, id: String, cx: &mut Context<Self>) {
        self.copies += 1;
        self.copied = Some(id);
        let ticket = self.copies;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(millis(COPIED_MS)).await;
            let _ = this.update(cx, |view, cx| {
                if view.copies == ticket {
                    view.copied = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn remove(&mut self, id: String, cx: &mut Context<Self>) {
        if self.leaving.is_some() {
            return;
        }
        self.leaving = Some(id.clone());
        let wait = millis(self.theme.m.anim);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |view, cx| {
                view.leaving = None;
                if view.model.remove(&id) {
                    view.pictures.remove(&id);
                    view.reveal();
                    view.send(Signal::Act(Act::Remove(id)), cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        if self.model.set_filter(filter) {
            self.settled(cx);
        }
    }

    fn settled(&mut self, cx: &mut Context<Self>) {
        self.round += 1;
        self.hovered = None;
        self.strip.set_offset(point(px(0.0), px(0.0)));
        self.reveal();
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let stroke = &event.keystroke;
        let mods = Mods {
            command: stroke.modifiers.platform,
            shift: stroke.modifiers.shift,
        };
        if self.editing {
            cx.stop_propagation();
            match (super::shortcut_key(stroke), mods.command) {
                ("escape" | "enter", false) => self.edit(false, cx),
                ("w", true) => self.send(Signal::Close, cx),
                _ => {}
            }
            return;
        }
        let before = self.model.filter();
        let outcome = self.model.key(super::shortcut_key(stroke), mods);
        if outcome != Outcome::Ignored {
            cx.stop_propagation();
        }
        if self.model.filter() == before {
            self.apply(outcome, cx);
        } else {
            self.settled(cx);
        }
    }

    fn menu(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.editing {
            return;
        }
        self.model.select(id);
        let Some(item) = self.model.item(id) else {
            return;
        };
        let entries = panel::item_menu(item, self.t);
        self.menu_for = Some(id.to_owned());
        self.send(Signal::Menu(entries), cx);
        cx.notify();
    }

    #[allow(clippy::too_many_arguments)]
    fn tool(
        &self,
        id: &str,
        icon: &'static str,
        tip: &str,
        keys: &str,
        tone: widgets::Tone,
        cx: &mut Context<Self>,
        on: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let t = self.theme.as_ref();
        let ink = color(t.c(if tone == widgets::Tone::Accent {
            "accent"
        } else {
            "text"
        }));
        let hover = color(if tone == widgets::Tone::Danger {
            t.c("hot").with_alpha(0.22)
        } else {
            t.c("hover")
        });
        let press = color(t.c("press"));
        div()
            .id(name(format!("{icon}-{id}")))
            .flex()
            .items_center()
            .justify_center()
            .w(px(TOOL))
            .h(px(TOOL))
            .rounded(px(6.0))
            .child(
                svg()
                    .path(assets::icon(icon))
                    .size(px(15.0))
                    .text_color(ink),
            )
            .hover(move |s| s.bg(hover))
            .active(move |s| s.bg(press))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                on(this, cx);
            }))
            .tooltip(widgets::tip(tip, keys, &self.theme))
            .tooltip_show_delay(millis(t.m.tip_delay))
    }

    fn tools(&self, item: &Item, cx: &mut Context<Self>) -> Div {
        let t = self.theme.as_ref();
        let words = self.t;
        let id = item.entry.id.as_str();
        let act = |cmd: MenuCmd| {
            let id = id.to_owned();
            move |this: &mut Self, cx: &mut Context<Self>| this.run(&id, cmd, cx)
        };
        let mut bar = div()
            .absolute()
            .top(px(6.0))
            .right(px(6.0))
            .flex()
            .items_center()
            .gap(px(1.0))
            .p(px(2.0))
            .rounded(px(8.0))
            .bg(color(t.c("bar")))
            .border_1()
            .border_color(color(t.c("barEdge")))
            .shadow(shadow(t, 0.5))
            .occlude();
        if item.present {
            let copied = self.copied.as_deref() == Some(id);
            bar = bar
                .child(if copied {
                    self.tool(
                        id,
                        "check",
                        words.copied,
                        "",
                        widgets::Tone::Accent,
                        cx,
                        act(MenuCmd::Copy),
                    )
                } else {
                    self.tool(
                        id,
                        "copy",
                        words.tip("copy"),
                        "⌘C",
                        widgets::Tone::Plain,
                        cx,
                        act(MenuCmd::Copy),
                    )
                })
                .child(self.tool(
                    id,
                    "open",
                    words.tip("open"),
                    "space",
                    widgets::Tone::Plain,
                    cx,
                    act(MenuCmd::Open),
                ))
                .child(self.tool(
                    id,
                    "folder",
                    words.tip("folder"),
                    "⌘R",
                    widgets::Tone::Plain,
                    cx,
                    act(MenuCmd::Reveal),
                ));
        }
        bar.child(self.tool(
            id,
            "trash",
            words.mac.hist_remove,
            "⌫",
            widgets::Tone::Danger,
            cx,
            act(MenuCmd::Remove),
        ))
    }

    fn restore(&self, id: &str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = self.theme.as_ref();
        let label = self.t.mac.hist_restore;
        let (wide, _) = self.card_size();
        let press = color(t.c("accent").with_alpha(0.8));
        let restore = div()
            .id(name(format!("restore-{id}")))
            .absolute()
            .right(px(restore_right()))
            .bottom(px(RESTORE_INSET))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(RESTORE_GAP))
            .h(px(RESTORE_HIGH))
            .rounded(px(RESTORE_HIGH / 2.0))
            .bg(color(t.c("accent")))
            .text_color(color(t.c("ground")))
            .text_size(px(t.m.size_sm))
            .font_weight(FontWeight::SEMIBOLD)
            .whitespace_nowrap()
            .shadow(shadow(t, 0.5))
            .active(move |s| s.bg(press))
            .debug_selector({
                let id = id.to_owned();
                move || format!("restore-{id}")
            });
        let restore = if restore_spelled(t, label, wide) {
            restore
                .px(px(RESTORE_PAD))
                .child(label)
                .child(div().opacity(0.75).child(RESTORE_KEY))
        } else {
            restore
                .w(px(RESTORE_SMALL))
                .child(RESTORE_KEY)
                .tooltip(widgets::tip(label, RESTORE_KEY, &self.theme))
                .tooltip_show_delay(millis(t.m.tip_delay))
        };
        restore
            .on_click(cx.listener({
                let id = id.to_owned();
                move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.run(&id, MenuCmd::Restore, cx);
                }
            }))
            .with_animation(
                name(format!("restore-in-{id}")),
                Animation::new(millis(t.m.anim_fast)),
                |button, shown| button.opacity(shown),
            )
    }

    fn thumb(&self, item: &Item, selected: bool, hovered: bool, cx: &mut Context<Self>) -> Div {
        let t = self.theme.as_ref();
        let entry = &item.entry;
        let id = entry.id.as_str();
        let fast = millis(t.m.anim_fast);
        let fade = if item.present { 1.0 } else { 0.3 };
        let scale = self.scale();
        let (wide, tall) = self.card_size();
        let mut frame = div()
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(px(wide))
            .h(px(tall))
            .rounded(px(CARD_RADIUS))
            .overflow_hidden()
            .bg(color(t.c("ground").with_alpha(0.62)))
            .debug_selector(|| format!("frame-{id}"));
        frame = match self.pictures.get(id) {
            Some(picture) => {
                let slot = panel::slot(picture.pixels, THUMB_DENSITY);
                let sharp = self.sharp.get(id).and_then(|sharp| sharp.image.clone());
                let image = img(sharp.unwrap_or_else(|| picture.image.clone()))
                    .debug_selector(|| format!("picture-{id}"));
                let image = if slot.cover {
                    image
                        .w(px(wide))
                        .h(px(tall))
                        .aspect_ratio((wide / tall) as f32)
                        .object_fit(ObjectFit::Cover)
                        .rounded(px(CARD_RADIUS))
                } else {
                    image
                        .w(px((slot.w * scale).round()))
                        .h(px((slot.h * scale).round()))
                        .rounded(px(3.0))
                };
                frame.child(div().opacity(fade).child(image))
            }
            None => frame.child(
                svg()
                    .path(assets::icon(entry.kind.badge().unwrap_or("camera")))
                    .size(px(28.0))
                    .text_color(color(t.c("dim").with_alpha(0.7 * fade))),
            ),
        };
        let edge = if hovered && !selected {
            t.c("accent").with_alpha(0.6)
        } else {
            t.c("thumbEdge")
        };
        frame = frame.child(
            div()
                .absolute()
                .inset_0()
                .rounded(px(CARD_RADIUS))
                .border_1()
                .border_color(color(edge)),
        );
        if let Some(icon) = entry.kind.badge() {
            let ink = color(t.c("pillText"));
            let mut badge = div()
                .absolute()
                .left(px(BADGE_INSET))
                .bottom(px(BADGE_INSET))
                .flex()
                .items_center()
                .gap(px(BADGE_GAP))
                .h(px(20.0))
                .px(px(BADGE_PAD))
                .rounded(px(10.0))
                .bg(color(t.c("pill")))
                .text_color(ink)
                .text_size(px(t.m.size_sm))
                .font_weight(FontWeight::SEMIBOLD)
                .child(
                    svg()
                        .path(assets::icon(icon))
                        .size(px(BADGE_ICON))
                        .text_color(ink),
                );
            if entry.kind.timed() && !entry.dims.is_empty() {
                badge = badge.child(name(entry.dims.clone()));
            }
            frame = frame.child(badge);
        }
        if let Some(icon) = entry.app.as_ref().and_then(|a| self.icons.get(&a.bundle)) {
            frame = frame.child(
                div()
                    .absolute()
                    .right(px(ICON_INSET))
                    .bottom(px(ICON_INSET))
                    .child(img(icon.clone()).w(px(ICON)).h(px(ICON))),
            );
        }
        if selected && item.present && !self.editing {
            frame = frame.child(self.restore(id, cx));
        }
        if selected {
            frame = frame.child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(CARD_RADIUS))
                    .border_2()
                    .border_color(color(t.c("accent")))
                    .with_animation(
                        name(format!("ring-{id}")),
                        Animation::new(fast),
                        |ring, shown| ring.opacity(shown),
                    ),
            );
        }
        if hovered && self.leaving.is_none() {
            frame = frame.child(self.tools(item, cx).with_animation(
                name(format!("tools-{id}")),
                Animation::new(fast),
                |bar, shown| bar.opacity(shown),
            ));
        }
        frame
    }

    fn card(&self, index: usize, item: &Item, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme.clone();
        let t = theme.as_ref();
        let words = self.t;
        let entry = &item.entry;
        let id = entry.id.clone();
        let selected = self.model.selected() == Some(id.as_str());
        let hovered = self.hovered.as_deref() == Some(id.as_str());
        let leaving = self.leaving.as_deref() == Some(id.as_str());
        let (wide, tall) = self.card_size();

        let age = (words.mac.hist_ago)(time::age(self.now, entry.at));
        let detail = if item.present {
            Some(panel::meta(entry))
                .filter(|meta| !meta.is_empty())
                .unwrap_or_else(|| entry.what.clone())
        } else {
            words.mac.hist_gone.to_owned()
        };
        let labels = div()
            .flex_1()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .gap(px(1.0))
            .debug_selector({
                let id = id.clone();
                move || format!("labels-{id}")
            })
            .child(
                div()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(color(t.c(if selected { "bright" } else { "text" })))
                    .child(name(age)),
            )
            .child(
                div()
                    .truncate()
                    .text_size(px(t.m.size_sm))
                    .text_color(self.ink(if item.present { "dim" } else { "hot" }))
                    .child(name(detail)),
            );
        let foot = div()
            .flex()
            .items_center()
            .w(px(wide))
            .h(px(CARD_FOOT))
            .px(px(FOOT_PAD))
            .child(labels);

        let body = div()
            .id(name(format!("card-{id}")))
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(CARD_SPACE))
            .w(px(wide))
            .on_hover(cx.listener({
                let id = id.clone();
                move |this, hovered: &bool, _, cx| {
                    if this.editing {
                        return;
                    }
                    if *hovered {
                        this.hovered = Some(id.clone());
                    } else if this.hovered.as_deref() == Some(id.as_str()) {
                        this.hovered = None;
                    }
                    cx.notify();
                }
            }))
            .on_click(cx.listener({
                let id = id.clone();
                move |this, event: &ClickEvent, _, cx| {
                    if this.editing {
                        return;
                    }
                    this.model.select(&id);
                    if event.click_count() >= 2 {
                        this.run(&id, MenuCmd::Restore, cx);
                    } else {
                        this.reveal();
                        cx.notify();
                    }
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener({
                    let id = id.clone();
                    move |this, _, _, cx| this.menu(&id, cx)
                }),
            )
            .child(self.thumb(item, selected, hovered, cx))
            .child(foot);
        let body = if self.editing {
            body
        } else {
            body.cursor_pointer()
        };

        let run = t.m.anim;
        let high = tall + CARD_SPACE + CARD_FOOT;
        let upright = self.position.upright();
        if leaving {
            return div()
                .flex_none()
                .overflow_hidden()
                .child(body)
                .with_animation(
                    name(format!("out-{id}")),
                    Animation::new(millis(run)).with_easing(ease_in_out),
                    move |card, gone| {
                        let left = f64::from(1.0 - gone);
                        let pull = px(-GAP * f64::from(gone));
                        let card = if upright {
                            card.h(px(high * left)).mb(pull)
                        } else {
                            card.w(px(wide * left)).mr(pull)
                        };
                        card.opacity(1.0 - gone)
                    },
                )
                .into_any_element();
        }
        let delay = panel::stagger(index);
        body.with_animation(
            name(format!("in-{}-{id}", self.round)),
            Animation::new(millis(delay + run)),
            move |card, at| {
                let shown = out_cubic(panel::delayed(f64::from(at), delay, run));
                card.opacity(shown as f32).top(px(RISE * (1.0 - shown)))
            },
        )
        .into_any_element()
    }

    fn pills(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme.as_ref();
        let hover = color(t.c("hover"));
        let text = color(t.c("text"));
        let mut row = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(2.0))
            .p(px(2.0))
            .rounded(px(9.0))
            .bg(hover)
            .debug_selector(|| "filters".to_owned());
        let upright = self.position.upright();
        let inner = self.frame.w - 2.0 * PAD;
        if upright {
            row = row.flex_wrap().w(px(inner));
        }
        for filter in Filter::ALL {
            let on = self.model.filter() == filter;
            let full = self.t.mac.hist_filters[filter.index()];
            let label = if upright {
                self.t.mac.hist_filters_column[filter.index()]
            } else {
                full
            };
            let mut pill = div()
                .id(("filter", filter.index()))
                .flex()
                .items_center()
                .gap(px(PILL_GAP))
                .h(px(24.0))
                .px(px(PILL_PAD))
                .rounded(px(7.0))
                .debug_selector(move || format!("filter-{}", filter.index()))
                .whitespace_nowrap()
                .font_weight(if on {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                });
            pill = if upright {
                pill.justify_center()
                    .w(px((inner - 6.0) / 2.0))
                    .px(px(PILL_PAD_COLUMN))
                    .child(div().min_w(px(0.0)).truncate().child(label))
            } else {
                pill.child(label)
            };
            pill = pill.child(
                div()
                    .text_size(px(t.m.size_sm))
                    .opacity(self.hush(0.65))
                    .child(name(self.model.count(filter).to_string())),
            );
            pill = if on {
                pill.bg(color(t.c("active")))
                    .text_color(self.ink("activeText"))
            } else {
                pill.text_color(self.ink("dim"))
                    .hover(move |s| s.bg(hover).text_color(text))
            };
            row = row.child(
                pill.on_click(cx.listener(move |this, _, _, cx| this.filter(filter, cx)))
                    .tooltip(widgets::tip(full, FILTER_KEYS[filter.index()], &self.theme))
                    .tooltip_show_delay(millis(t.m.tip_delay)),
            );
        }
        row
    }

    fn header(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme.as_ref();
        let words = self.t;
        let title = div()
            .flex_1()
            .min_w(px(0.0))
            .flex()
            .items_center()
            .gap(px(TITLE_GAP))
            .child(
                svg()
                    .path(assets::icon("history"))
                    .size(px(t.m.icon))
                    .text_color(color(t.c("accent"))),
            )
            .child(
                div()
                    .truncate()
                    .text_size(px(t.m.size + 2.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(color(t.c("bright")))
                    .child(words.mac.hist_title),
            );
        let upright = self.position.upright();
        let inset = if upright {
            BUTTON_PAD_COLUMN
        } else {
            BUTTON_PAD
        };
        let actions = if self.editing {
            div()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(BUTTON_GAP))
                .child(
                    widgets::push_button(
                        "history-reset",
                        words.mac.hist_reset,
                        false,
                        t,
                        cx.listener(|this, _, _, cx| this.reset(cx)),
                    )
                    .flex_none()
                    .px(px(inset))
                    .whitespace_nowrap()
                    .debug_selector(|| "history-reset".to_owned()),
                )
                .child(
                    widgets::push_button(
                        "history-done",
                        words.mac.hist_done,
                        true,
                        t,
                        cx.listener(|this, _, _, cx| this.edit(false, cx)),
                    )
                    .flex_none()
                    .px(px(inset))
                    .whitespace_nowrap()
                    .debug_selector(|| "history-done".to_owned()),
                )
        } else {
            self.buttons(cx)
        };
        let bar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(if upright && self.editing {
                BAR_GAP_COLUMN
            } else {
                BAR_GAP
            }))
            .h(px(HEADER))
            .pl(px(PAD))
            .pr(px(PAD - 6.0))
            .child(title);
        if upright {
            return div()
                .flex()
                .flex_col()
                .flex_none()
                .pb(px(8.0))
                .child(bar.child(actions.flex_none()))
                .child(div().flex().justify_center().child(self.pills(cx)));
        }
        bar.child(self.pills(cx)).child(actions.flex_1())
    }

    fn buttons(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme.as_ref();
        let words = self.t;
        let button =
            |id: &'static str, icon: &'static str, tip: &'static str, keys: &'static str| {
                widgets::ToolButton {
                    id: id.into(),
                    icon,
                    tip,
                    keys,
                    ..widgets::ToolButton::default()
                }
            };
        div()
            .flex()
            .items_center()
            .justify_end()
            .gap(px(t.m.gap))
            .child(
                widgets::tool_button(
                    &button("history-resize", "resize", words.mac.hist_resize, ""),
                    &self.theme,
                    cx.listener(|this, _, _, cx| this.edit(true, cx)),
                )
                .debug_selector(|| "history-resize".to_owned()),
            )
            .child(widgets::tool_button(
                &button("history-more", "more", words.mac.hist_more, ""),
                &self.theme,
                cx.listener(|this, _, _, cx| {
                    let entries = panel::more_menu(this.model.is_empty(), this.t);
                    this.send(Signal::Menu(entries), cx);
                }),
            ))
            .child(widgets::tool_button(
                &button("history-close", "close", words.menu.close, "esc"),
                &self.theme,
                cx.listener(|this, _, _, cx| this.send(Signal::Close, cx)),
            ))
    }

    fn grips(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let accent = color(self.theme.c("accent"));
        let (long, thick) = GRIP_MARK;
        resize::edges(self.position)
            .into_iter()
            .map(|edge| {
                let bar = div()
                    .id(edge.name())
                    .absolute()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor(cursor_style(edge.cursor()))
                    .occlude()
                    .debug_selector(|| format!("grip-{}", edge.name()));
                let bar = match edge {
                    Edge::Top => bar.top_0().left_0().right_0().h(px(GRIP)),
                    Edge::Bottom => bar.bottom_0().left_0().right_0().h(px(GRIP)),
                    Edge::Left => bar.left_0().top_0().bottom_0().w(px(GRIP)),
                    Edge::Right => bar.right_0().top_0().bottom_0().w(px(GRIP)),
                };
                let mark = div().rounded(px(thick / 2.0)).bg(accent);
                let mark = if edge.sideways() {
                    mark.w(px(thick)).h(px(long))
                } else {
                    mark.w(px(long)).h(px(thick))
                };
                bar.child(mark)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            this.grab(edge, event, cx);
                        }),
                    )
                    .into_any_element()
            })
            .collect()
    }

    fn tracker(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                window.on_mouse_event({
                    let view = view.clone();
                    move |event: &MouseMoveEvent, phase, _, cx| {
                        if phase == DispatchPhase::Bubble {
                            view.update(cx, |this, cx| this.pull(event, cx));
                        }
                    }
                });
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble {
                        view.update(cx, |this, cx| this.release(cx));
                    }
                });
            },
        )
        .absolute()
        .size_full()
    }

    fn vacant(&self) -> Div {
        let t = self.theme.as_ref();
        let words = self.t;
        let mut note = div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .px(px(PAD))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(44.0))
                    .h(px(44.0))
                    .mb(px(4.0))
                    .rounded(px(22.0))
                    .bg(color(t.c("hover")))
                    .child(
                        svg()
                            .path(assets::icon("history"))
                            .size(px(22.0))
                            .text_color(self.ink("dim")),
                    ),
            );
        if self.model.is_empty() {
            note = note
                .child(
                    div()
                        .text_size(px(t.m.size + 3.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(color(t.c("bright")))
                        .child(words.mac.hist_empty),
                )
                .child(
                    div()
                        .max_w(px(420.0))
                        .text_center()
                        .text_color(self.ink("dim"))
                        .child(name((words.mac.hist_empty_body)(time::kept(self.hours)))),
                );
        } else {
            note = note.child(div().text_color(self.ink("dim")).child(words.mac.hist_none));
        }
        note
    }

    fn footer(&self) -> Div {
        let t = self.theme.as_ref();
        let (count, hint, hint_column) = if self.editing {
            (
                format!("{:.0} × {:.0}", self.frame.w, self.frame.h),
                self.t.mac.hist_resize_hint,
                self.t.mac.hist_resize_hint_column,
            )
        } else {
            (
                (self.t.mac.hist_count)(self.model.total(), time::kept(self.hours)),
                self.t.mac.hist_hint,
                self.t.mac.hist_hint_column,
            )
        };
        let bar = div()
            .flex()
            .flex_none()
            .px(px(PAD))
            .border_t_1()
            .border_color(color(t.c("sep").with_alpha(0.5)))
            .text_size(px(t.m.size_sm))
            .text_color(self.ink("dim"));
        let quiet = self.hush(0.8);
        if self.position.upright() {
            return bar
                .flex_col()
                .justify_center()
                .gap(px(2.0))
                .h(px(FOOTER_COLUMN))
                .child(div().truncate().child(name(count)))
                .child(
                    div()
                        .truncate()
                        .opacity(quiet)
                        .debug_selector(|| "history-hint".to_owned())
                        .child(hint_column),
                );
        }
        bar.items_center()
            .gap(px(16.0))
            .h(px(FOOTER))
            .child(div().flex_none().whitespace_nowrap().child(name(count)))
            .child(div().flex_1())
            .child(div().min_w(px(0.0)).truncate().opacity(quiet).child(hint))
    }
}

impl Render for HistoryView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sharpen(window, cx);
        let theme = self.theme.clone();
        let t = theme.as_ref();
        let shown = self.model.visible();
        let middle = if shown.is_empty() {
            self.vacant().into_any_element()
        } else {
            let cards: Vec<AnyElement> = shown
                .iter()
                .enumerate()
                .map(|(index, item)| self.card(index, item, cx))
                .collect();
            let strip = div()
                .id("history-strip")
                .flex_1()
                .flex()
                .gap(px(GAP))
                .pt(px(STRIP_TOP));
            let strip = if self.position.upright() {
                strip
                    .flex_col()
                    .items_center()
                    .pb(px(PAD))
                    .overflow_y_scroll()
            } else {
                strip.items_start().px(px(PAD)).overflow_x_scroll()
            };
            strip
                .track_scroll(&self.strip)
                .children(cards)
                .into_any_element()
        };
        let run = t.m.anim;
        let position = self.position;
        let content = div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .child(self.header(cx))
            .child(middle)
            .child(self.footer())
            .with_animation(
                "history-in",
                Animation::new(millis(run)),
                move |content, at| {
                    let shown = out_cubic(f64::from(at));
                    let (dx, dy) = panel::slide(position, shown);
                    content.opacity(shown as f32).left(px(dx)).top(px(dy))
                },
            );
        let surface = if self.frosted {
            t.c("raised").with_alpha(panel::frost(t.dark))
        } else {
            t.c("bar")
        };
        let mut root = div()
            .id("history")
            .relative()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if !*hovered && this.hovered.take().is_some() {
                    cx.notify();
                }
            }))
            .rounded(px(RADIUS))
            .overflow_hidden()
            .bg(color(surface))
            .border_1()
            .border_color(color(t.c(if self.editing { "accent" } else { "barEdge" })))
            .font_family(SharedString::from(t.family.clone()))
            .text_size(px(t.m.size))
            .text_color(color(t.c("text")))
            .child(content);
        if self.editing {
            root = root.child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(RADIUS))
                    .border_2()
                    .border_color(color(t.c("accent")))
                    .debug_selector(|| "history-outline".to_owned()),
            );
        }
        let mut shell = div().relative().size_full().child(root);
        if self.editing {
            shell = shell.children(self.grips(cx)).child(self.tracker(cx));
        }
        shell
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use std::cell::RefCell;

    use gpui::{Modifiers, TestAppContext, VisualTestContext};
    use image::RgbaImage;
    use screepy_core::config::Config;
    use screepy_core::history::panel::{CARD_H, CARD_W, COLUMN_W};
    use screepy_core::history::time::Kept;
    use screepy_core::history::{App as Source, Entry, Kind};
    use screepy_core::i18n::{EN, TR};

    use super::*;
    use crate::ui::card::render_image;

    type Log = Rc<RefCell<Vec<Signal>>>;

    const NOW: i64 = 1_800_000_000;
    const CARD_TALL: f64 = CARD_H + CARD_SPACE + CARD_FOOT;
    const SCREEN: Rect = Rect {
        x: 0.0,
        y: 25.0,
        w: 1512.0,
        h: 957.0,
    };

    thread_local! {
        static POINTER: std::cell::Cell<Option<Point>> = const { std::cell::Cell::new(None) };
        static WANTS: RefCell<Vec<Signal>> = const { RefCell::new(Vec::new()) };
    }

    fn entry(id: &str, kind: Kind, age: i64) -> Entry {
        Entry {
            id: id.to_owned(),
            kind,
            at: NOW - age,
            file: Some(format!("/tmp/screepy-history-{id}.png").into()),
            kept: None,
            thumb: None,
            still: None,
            width: 800,
            height: 500,
            bytes: 0,
            millis: 0,
            what: "Region · 12:00".into(),
            dims: if kind.timed() { "0:12" } else { "800 × 500" }.into(),
            app: Some(Source {
                bundle: "com.example.editor".into(),
                name: "Editor".into(),
            }),
            screen: String::new(),
            area: None,
        }
    }

    fn items() -> Vec<Item> {
        [
            ("a", Kind::Photo, 3, true),
            ("b", Kind::Video, 90, true),
            ("c", Kind::Gif, 4000, true),
            ("d", Kind::Copy, 9000, false),
        ]
        .into_iter()
        .map(|(id, kind, age, present)| Item {
            entry: entry(id, kind, age),
            present,
        })
        .collect()
    }

    fn open(
        items: Vec<Item>,
        cx: &mut TestAppContext,
    ) -> (gpui::Entity<HistoryView>, Log, &mut VisualTestContext) {
        open_at(items, Position::Top, cx)
    }

    fn open_at(
        items: Vec<Item>,
        position: Position,
        cx: &mut TestAppContext,
    ) -> (gpui::Entity<HistoryView>, Log, &mut VisualTestContext) {
        open_in(items, position, &EN, cx)
    }

    fn open_in<'a>(
        items: Vec<Item>,
        position: Position,
        t: &'static Strings,
        cx: &'a mut TestAppContext,
    ) -> (gpui::Entity<HistoryView>, Log, &'a mut VisualTestContext) {
        let (view, log, cx) = open_sized(items, position, None, 2, t, cx);
        view.update(cx, |v, cx| v.listen(cx));
        cx.run_until_parked();
        (view, log, cx)
    }

    fn open_sized<'a>(
        items: Vec<Item>,
        position: Position,
        saved: Option<Size>,
        pictured: usize,
        t: &'static Strings,
        cx: &'a mut TestAppContext,
    ) -> (gpui::Entity<HistoryView>, Log, &'a mut VisualTestContext) {
        let log: Log = Rc::new(RefCell::new(Vec::new()));
        let seen = log.clone();
        let on: OnSignal = Rc::new(move |signal, _| match signal {
            Signal::Sharpen { .. } => WANTS.with_borrow_mut(|wants| wants.push(signal)),
            _ => seen.borrow_mut().push(signal),
        });
        let theme = Rc::new(Theme::resolve(&Config::default(), true));
        let pictures = items
            .iter()
            .take(pictured)
            .zip([(416, 256), (448, 304)].into_iter().cycle())
            .map(|(item, pixels)| {
                let picture = Picture {
                    image: render_image(RgbaImage::new(pixels.0, pixels.1)),
                    pixels,
                };
                (item.entry.id.clone(), picture)
            })
            .collect();
        let mut icons = Icons::new();
        icons.insert(
            "com.example.editor".into(),
            render_image(RgbaImage::new(64, 64)),
        );
        let setup = Setup {
            items,
            pictures,
            icons,
            hours: 24,
            position,
            visible: SCREEN,
            frame: resize::frame(&SCREEN, position, saved),
            pointer: Rc::new(|| POINTER.get()),
            now: NOW,
            theme,
            t,
            on,
        };
        POINTER.set(None);
        WANTS.take();
        let (view, cx) = cx.add_window_view(|window, cx| HistoryView::new(setup, window, cx));
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(600));
        cx.run_until_parked();
        log.borrow_mut().retain(|signal| *signal != Signal::Restyle);
        (view, log, cx)
    }

    fn selected(view: &gpui::Entity<HistoryView>, cx: &mut VisualTestContext) -> Option<String> {
        view.read_with(cx, |v, _| v.model().selected().map(str::to_owned))
    }

    fn card_at(index: usize) -> gpui::Point<gpui::Pixels> {
        let x = PAD + (CARD_W + GAP) * index as f64 + CARD_W / 2.0;
        point(px(x), px(HEADER + STRIP_TOP + CARD_H / 2.0))
    }

    #[gpui::test]
    fn arrows_move_and_return_restores(cx: &mut TestAppContext) {
        let (view, log, cx) = open(items(), cx);
        assert_eq!(selected(&view, cx).as_deref(), Some("a"));
        cx.simulate_keystrokes("right");
        assert_eq!(selected(&view, cx).as_deref(), Some("b"));
        cx.simulate_keystrokes("tab tab tab");
        assert_eq!(selected(&view, cx).as_deref(), Some("a"));
        cx.simulate_keystrokes("shift-tab");
        assert_eq!(selected(&view, cx).as_deref(), Some("d"));
        cx.simulate_keystrokes("enter");
        assert!(log.borrow().is_empty(), "a capture whose file is gone");
        cx.simulate_keystrokes("left enter");
        assert_eq!(
            log.borrow_mut().pop(),
            Some(Signal::Act(Act::Restore("c".into())))
        );
        cx.simulate_keystrokes("escape");
        assert_eq!(log.borrow_mut().pop(), Some(Signal::Close));
    }

    #[gpui::test]
    fn command_digits_filter_the_strip(cx: &mut TestAppContext) {
        let (view, log, cx) = open(items(), cx);
        cx.simulate_keystrokes("cmd-3");
        let (filter, shown) =
            view.read_with(cx, |v, _| (v.model().filter(), v.model().visible().len()));
        assert_eq!((filter, shown), (Filter::Videos, 1));
        assert_eq!(selected(&view, cx).as_deref(), Some("b"));
        cx.simulate_keystrokes("cmd-4");
        assert_eq!(selected(&view, cx).as_deref(), Some("c"));
        cx.simulate_keystrokes("cmd-2");
        assert_eq!(selected(&view, cx).as_deref(), Some("a"));
        cx.simulate_keystrokes("cmd-1");
        assert_eq!(view.read_with(cx, |v, _| v.model().visible().len()), 4);
        cx.simulate_keystrokes("cmd-4 cmd-1");
        assert_eq!(selected(&view, cx).as_deref(), Some("a"));
        assert!(log.borrow().is_empty());
    }

    #[gpui::test]
    fn delete_removes_after_the_card_has_collapsed(cx: &mut TestAppContext) {
        let (view, log, cx) = open(items(), cx);
        cx.simulate_keystrokes("backspace");
        assert!(log.borrow().is_empty());
        assert_eq!(view.read_with(cx, |v, _| v.model().total()), 4);
        cx.executor().advance_clock(Duration::from_millis(400));
        cx.run_until_parked();
        assert_eq!(
            log.borrow_mut().pop(),
            Some(Signal::Act(Act::Remove("a".into())))
        );
        assert_eq!(view.read_with(cx, |v, _| v.model().total()), 3);
        assert_eq!(selected(&view, cx).as_deref(), Some("b"));
        cx.simulate_keystrokes("cmd-c");
        assert_eq!(
            log.borrow_mut().pop(),
            Some(Signal::Act(Act::Copy("b".into())))
        );
    }

    #[gpui::test]
    fn clicks_select_restore_and_open_the_menu(cx: &mut TestAppContext) {
        let (view, log, cx) = open(items(), cx);
        let none = Modifiers::default();
        cx.simulate_click(card_at(1), none);
        assert_eq!(selected(&view, cx).as_deref(), Some("b"));
        assert!(log.borrow().is_empty());
        cx.simulate_mouse_down(card_at(2), MouseButton::Right, none);
        cx.simulate_mouse_up(card_at(2), MouseButton::Right, none);
        assert_eq!(selected(&view, cx).as_deref(), Some("c"));
        let menu = log.borrow_mut().pop();
        let Some(Signal::Menu(entries)) = menu else {
            panic!("no menu: {menu:?}");
        };
        assert_eq!(entries.len(), 7);
        view.update(cx, |v, cx| v.command(MenuCmd::Open, cx));
        cx.run_until_parked();
        assert_eq!(
            log.borrow_mut().pop(),
            Some(Signal::Act(Act::Open("c".into())))
        );
        view.update(cx, |v, cx| v.command(MenuCmd::Clear, cx));
        cx.run_until_parked();
        assert_eq!(log.borrow_mut().pop(), Some(Signal::Act(Act::Clear)));
        assert!(view.read_with(cx, |v, _| v.model().is_empty()));
    }

    #[gpui::test]
    fn an_empty_history_still_answers_the_keyboard(cx: &mut TestAppContext) {
        let (view, log, cx) = open(Vec::new(), cx);
        cx.simulate_keystrokes("right enter backspace cmd-2");
        assert_eq!(selected(&view, cx), None);
        assert!(log.borrow().is_empty());
        cx.simulate_keystrokes("cmd-w");
        assert_eq!(log.borrow_mut().pop(), Some(Signal::Close));
    }

    #[gpui::test]
    fn a_taller_picture_stays_inside_its_frame(cx: &mut TestAppContext) {
        let (_view, _log, cx) = open(items(), cx);
        for (frame, picture) in [("frame-a", "picture-a"), ("frame-b", "picture-b")] {
            let frame = cx.debug_bounds(frame).expect("the frame is drawn");
            let picture = cx.debug_bounds(picture).expect("the picture is drawn");
            assert_eq!(frame.size, gpui::size(px(CARD_W), px(CARD_H)));
            assert_eq!(picture, frame);
        }
    }

    fn tall(pixels: gpui::Pixels) -> f64 {
        f64::from(f32::from(pixels))
    }

    #[gpui::test]
    fn a_column_stacks_the_cards_and_follows_up_and_down(cx: &mut TestAppContext) {
        for position in [Position::Left, Position::Right] {
            let (view, log, cx) = open_at(items(), position, cx);
            cx.simulate_resize(gpui::size(px(COLUMN_W), px(700.0)));
            cx.run_until_parked();
            let filters = cx.debug_bounds("filters").expect("the filters are drawn");
            assert_eq!(tall(filters.left()), PAD);
            assert_eq!(tall(filters.right()), COLUMN_W - PAD);
            assert_eq!(tall(filters.size.height), 54.0);
            assert!(tall(filters.top()) >= HEADER);
            let a = cx
                .debug_bounds("frame-a")
                .expect("the first frame is drawn");
            let b = cx
                .debug_bounds("frame-b")
                .expect("the second frame is drawn");
            assert_eq!(a.size, gpui::size(px(CARD_W), px(CARD_H)));
            assert_eq!(b.size, a.size);
            assert_eq!(b.origin.x, a.origin.x);
            let step = tall(b.origin.y) - tall(a.origin.y);
            assert!((step - (CARD_TALL + GAP)).abs() < 0.5, "{step}");
            assert!(tall(a.origin.y) > tall(filters.bottom()));
            assert_eq!(tall(a.left()), (COLUMN_W - CARD_W) / 2.0);
            let hidden = cx
                .debug_bounds("frame-d")
                .expect("the last frame is laid out");
            assert!(tall(hidden.bottom()) > 700.0 - FOOTER_COLUMN);
            for (frame, picture) in [(a, "picture-a"), (b, "picture-b")] {
                let picture = cx.debug_bounds(picture).expect("the picture is drawn");
                assert_eq!(picture, frame);
            }
            assert_eq!(selected(&view, cx).as_deref(), Some("a"));
            cx.simulate_keystrokes("up");
            assert_eq!(selected(&view, cx).as_deref(), Some("a"));
            cx.simulate_keystrokes("down down");
            assert_eq!(selected(&view, cx).as_deref(), Some("c"));
            cx.simulate_keystrokes("up");
            assert_eq!(selected(&view, cx).as_deref(), Some("b"));
            cx.simulate_keystrokes("right left left");
            assert_eq!(selected(&view, cx).as_deref(), Some("a"));
            cx.simulate_keystrokes("cmd-down");
            assert_eq!(selected(&view, cx).as_deref(), Some("d"));
            cx.run_until_parked();
            let shown = cx.debug_bounds("frame-d").expect("the last frame is drawn");
            assert!(tall(shown.bottom()) <= 700.0 - FOOTER_COLUMN, "{shown:?}");
            assert_eq!(shown.left(), a.left());
            cx.simulate_keystrokes("cmd-up");
            assert_eq!(selected(&view, cx).as_deref(), Some("a"));
            cx.run_until_parked();
            assert!(log.borrow().is_empty());
            let b = cx
                .debug_bounds("frame-b")
                .expect("the second frame is drawn");
            cx.simulate_click(b.center(), Modifiers::default());
            assert_eq!(selected(&view, cx).as_deref(), Some("b"));
            cx.simulate_keystrokes("down enter");
            assert_eq!(
                log.borrow_mut().pop(),
                Some(Signal::Act(Act::Restore("c".into())))
            );
        }
    }

    #[gpui::test]
    fn a_strip_ignores_up_and_down(cx: &mut TestAppContext) {
        for position in [Position::Top, Position::Bottom] {
            let (view, _log, cx) = open_at(items(), position, cx);
            let a = cx
                .debug_bounds("frame-a")
                .expect("the first frame is drawn");
            let b = cx
                .debug_bounds("frame-b")
                .expect("the second frame is drawn");
            assert_eq!(b.origin.y, a.origin.y);
            let step = tall(b.origin.x) - tall(a.origin.x);
            assert!((step - (CARD_W + GAP)).abs() < 0.5, "{step}");
            cx.simulate_keystrokes("down");
            assert_eq!(selected(&view, cx).as_deref(), Some("a"));
            cx.simulate_keystrokes("right up");
            assert_eq!(selected(&view, cx).as_deref(), Some("b"));
        }
    }

    fn follow(view: &gpui::Entity<HistoryView>, cx: &mut VisualTestContext) -> Rect {
        let frame = view.read_with(cx, |v, _| v.frame());
        cx.simulate_resize(gpui::size(px(frame.w), px(frame.h)));
        cx.run_until_parked();
        frame
    }

    fn press(what: &'static str, cx: &mut VisualTestContext) {
        let spot = cx
            .debug_bounds(what)
            .unwrap_or_else(|| panic!("{what} is drawn"))
            .center();
        cx.simulate_click(spot, Modifiers::default());
        cx.run_until_parked();
    }

    fn hold(grip: &'static str, cx: &mut VisualTestContext) -> gpui::Point<Pixels> {
        let spot = cx
            .debug_bounds(grip)
            .unwrap_or_else(|| panic!("{grip} is drawn"))
            .center();
        cx.simulate_mouse_down(spot, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        spot
    }

    fn pull(
        from: gpui::Point<Pixels>,
        by: (f64, f64),
        cx: &mut VisualTestContext,
    ) -> gpui::Point<Pixels> {
        let to = point(from.x + px(by.0), from.y + px(by.1));
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        to
    }

    fn let_go(at: gpui::Point<Pixels>, cx: &mut VisualTestContext) {
        cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
    }

    fn editing(view: &gpui::Entity<HistoryView>, cx: &mut VisualTestContext) -> bool {
        view.read_with(cx, |v, _| v.editing())
    }

    #[gpui::test]
    fn edit_mode_is_entered_by_its_button_and_left_without_closing(cx: &mut TestAppContext) {
        let (view, log, cx) = open(items(), cx);
        follow(&view, cx);
        assert!(!editing(&view, cx));
        for hidden in ["history-outline", "grip-bottom", "history-done"] {
            assert!(cx.debug_bounds(hidden).is_none(), "{hidden}");
        }
        press("history-resize", cx);
        assert!(editing(&view, cx));
        assert!(cx.debug_bounds("history-resize").is_none());
        let outline = cx.debug_bounds("history-outline").expect("the outline");
        assert_eq!(outline.size, gpui::size(px(1318.0), px(260.0)));
        for grip in ["grip-bottom", "grip-left", "grip-right"] {
            assert!(cx.debug_bounds(grip).is_some(), "{grip}");
        }
        assert!(cx.debug_bounds("grip-top").is_none());
        let bottom = cx.debug_bounds("grip-bottom").expect("the bottom grip");
        assert_eq!(tall(bottom.bottom()), 262.0);
        assert_eq!(tall(bottom.size.width), 1320.0);

        cx.simulate_keystrokes("right tab cmd-3 backspace space cmd-c");
        assert_eq!(selected(&view, cx).as_deref(), Some("a"));
        assert_eq!(view.read_with(cx, |v, _| v.model().filter()), Filter::All);
        let none = Modifiers::default();
        cx.simulate_click(card_at(1), none);
        cx.simulate_mouse_down(card_at(2), MouseButton::Right, none);
        cx.simulate_mouse_up(card_at(2), MouseButton::Right, none);
        cx.run_until_parked();
        assert_eq!(selected(&view, cx).as_deref(), Some("a"));
        assert!(cx.debug_bounds("restore-a").is_none());
        assert!(log.borrow().is_empty(), "{:?}", log.borrow());

        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(!editing(&view, cx));
        assert!(log.borrow().is_empty(), "{:?}", log.borrow());
        assert!(cx.debug_bounds("history-outline").is_none());
        assert!(cx.debug_bounds("grip-bottom").is_none());

        view.update(cx, |v, cx| v.command(MenuCmd::Resize, cx));
        cx.run_until_parked();
        assert!(editing(&view, cx));
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(!editing(&view, cx));
        assert!(log.borrow().is_empty(), "{:?}", log.borrow());

        press("history-resize", cx);
        press("history-done", cx);
        assert!(!editing(&view, cx));
        assert!(log.borrow().is_empty(), "{:?}", log.borrow());
        cx.simulate_keystrokes("right");
        assert_eq!(selected(&view, cx).as_deref(), Some("b"));
        cx.simulate_keystrokes("escape");
        assert_eq!(log.borrow_mut().pop(), Some(Signal::Close));

        press("history-resize", cx);
        cx.simulate_keystrokes("cmd-w");
        assert_eq!(log.borrow_mut().pop(), Some(Signal::Close));
    }

    fn hold_at(spot: gpui::Point<Pixels>, cx: &mut VisualTestContext) -> gpui::Point<Pixels> {
        cx.simulate_mouse_down(spot, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        spot
    }

    #[gpui::test]
    fn the_outermost_points_of_an_edge_start_a_resize(cx: &mut TestAppContext) {
        let (view, _log, cx) = open(items(), cx);
        let start = follow(&view, cx);
        assert_eq!((start.w, start.h), (1320.0, 262.0));
        press("history-resize", cx);
        for y in [261.0, 261.9, 252.0] {
            let from = hold_at(point(px(660.0), px(y)), cx);
            let at = pull(from, (0.0, 40.0), cx);
            assert_eq!(view.read_with(cx, |v, _| v.frame().h), 302.0, "from {y}");
            let_go(at, cx);
            press("history-reset", cx);
            follow(&view, cx);
        }
        let from = hold_at(point(px(660.0), px(251.0)), cx);
        let at = pull(from, (0.0, 40.0), cx);
        assert_eq!(view.read_with(cx, |v, _| v.frame().h), 262.0);
        let_go(at, cx);
        for (x, by) in [(0.0, 50.0), (0.9, 50.0), (1319.0, -50.0), (1319.9, -50.0)] {
            let from = hold_at(point(px(x), px(130.0)), cx);
            let at = pull(from, (by, 0.0), cx);
            assert_eq!(view.read_with(cx, |v, _| v.frame().w), 1220.0, "from {x}");
            let_go(at, cx);
            press("history-reset", cx);
            follow(&view, cx);
        }

        let (view, _log, cx) = open_at(items(), Position::Left, cx);
        let start = follow(&view, cx);
        press("history-resize", cx);
        for (spot, by, size) in [
            ((140.0, 0.0), (0.0, 30.0), (COLUMN_W, start.h - 60.0)),
            (
                (140.0, start.h - 0.1),
                (0.0, -30.0),
                (COLUMN_W, start.h - 60.0),
            ),
            (
                (COLUMN_W - 0.1, 400.0),
                (40.0, 0.0),
                (COLUMN_W + 40.0, start.h),
            ),
        ] {
            let from = hold_at(point(px(spot.0), px(spot.1)), cx);
            let at = pull(from, by, cx);
            let frame = view.read_with(cx, |v, _| v.frame());
            assert_eq!((frame.w, frame.h), size, "from {spot:?}");
            let_go(at, cx);
            press("history-reset", cx);
            follow(&view, cx);
        }
    }

    #[gpui::test]
    fn the_narrowest_column_keeps_two_rows_of_short_filters(cx: &mut TestAppContext) {
        let (view, _log, cx) = open_in(items(), Position::Left, &TR, cx);
        follow(&view, cx);
        press("history-resize", cx);
        POINTER.set(Some(Point::new(800.0, 500.0)));
        let from = hold("grip-right", cx);
        POINTER.set(Some(Point::new(-4000.0, 500.0)));
        let at = pull(from, (0.0, 0.0), cx);
        let_go(at, cx);
        let frame = follow(&view, cx);
        assert_eq!(frame.w, 238.0);
        let inner = 238.0 - 2.0 * PAD;
        let filters = cx.debug_bounds("filters").expect("the filters are drawn");
        assert_eq!(tall(filters.size.width), inner);
        assert_eq!(tall(filters.size.height), 54.0);
        for index in 0..4 {
            let pill = cx
                .debug_bounds(match index {
                    0 => "filter-0",
                    1 => "filter-1",
                    2 => "filter-2",
                    _ => "filter-3",
                })
                .expect("the pill is drawn");
            assert_eq!(tall(pill.size.width), (inner - 6.0) / 2.0);
            assert!(tall(pill.left()) >= PAD && tall(pill.right()) <= 238.0 - PAD);
        }
        let hint = cx.debug_bounds("history-hint").expect("the hint is drawn");
        assert!(tall(hint.left()) >= PAD);
        for button in ["history-reset", "history-done"] {
            assert!(cx.debug_bounds(button).is_some(), "{button}");
        }
    }

    fn label_room(card: f64) -> f64 {
        card - 2.0 * FOOT_PAD
    }

    fn wide(text: &str, size: f64) -> f64 {
        measure(crate::fonts::INTER_SEMIBOLD, text, size).0
    }

    #[test]
    fn the_narrowest_column_has_room_for_its_texts_in_both_languages() {
        let theme = Theme::resolve(&Config::default(), true);
        let m = &theme.m;
        let least = resize::least(&SCREEN, true).w;
        assert_eq!(least, 238.0);
        let inner = least - 2.0 * PAD;
        let pill = (inner - 6.0) / 2.0 - 2.0 * PILL_PAD_COLUMN;
        for t in [&EN, &TR] {
            let words = &t.mac;
            let button = |label: &str| wide(label, m.size + 1.0) + 2.0 * BUTTON_PAD_COLUMN + 2.0;
            let header = PAD
                + m.icon
                + TITLE_GAP
                + wide(words.hist_title, m.size + 2.0)
                + BAR_GAP_COLUMN
                + button(words.hist_reset)
                + BUTTON_GAP
                + button(words.hist_done)
                + PAD
                - 6.0;
            assert!(header <= least, "{}: header {header}", t.lang);
            for label in words.hist_filters_column {
                let needs = wide(label, m.size) + PILL_GAP + wide("888", m.size_sm);
                assert!(needs <= pill, "{}: {label} {needs}", t.lang);
            }
            for line in [
                words.hist_resize_hint_column.to_owned(),
                words.hist_hint_column.to_owned(),
                (words.hist_count)(1888, Kept::Hours(24)),
                (words.hist_count)(1888, Kept::Days(30)),
                "592 × 1100".to_owned(),
            ] {
                let needs = wide(&line, m.size_sm);
                assert!(needs <= inner, "{}: {line} {needs}", t.lang);
            }
        }
    }

    #[gpui::test]
    fn dragging_the_free_edge_of_a_strip_resizes_it_and_its_cards(cx: &mut TestAppContext) {
        for position in [Position::Top, Position::Bottom] {
            let (view, log, cx) = open_at(items(), position, cx);
            let start = follow(&view, cx);
            assert_eq!(start, panel::frame(&SCREEN, position));
            press("history-resize", cx);
            let (grip, away) = if position == Position::Top {
                ("grip-bottom", 1.0)
            } else {
                ("grip-top", -1.0)
            };
            POINTER.set(Some(Point::new(700.0, 500.0)));
            let from = hold(grip, cx);
            POINTER.set(Some(Point::new(700.0, 500.0 + 64.0 * away)));
            let at = pull(from, (0.0, 64.0 * away), cx);
            let grown = resize::frame(&SCREEN, position, Some(Size::new(1320.0, 326.0)));
            assert_eq!(view.read_with(cx, |v, _| v.frame()), grown);
            assert_eq!(grown.w, start.w);
            assert_eq!(log.borrow().last(), Some(&Signal::Frame(grown)));
            follow(&view, cx);
            let a = cx.debug_bounds("frame-a").expect("the first frame");
            let b = cx.debug_bounds("frame-b").expect("the second frame");
            assert_eq!(a.size, gpui::size(px(312.0), px(192.0)));
            assert_eq!(b.size, a.size);
            assert_eq!(tall(b.left()) - tall(a.left()), 312.0 + GAP);
            assert!(tall(a.bottom()) + CARD_SPACE + CARD_FOOT <= 326.0 - FOOTER);
            for (frame, picture) in [(a, "picture-a"), (b, "picture-b")] {
                let picture = cx.debug_bounds(picture).expect("the picture is drawn");
                assert_eq!(picture, frame);
            }

            POINTER.set(Some(Point::new(700.0, 500.0 + 3000.0 * away)));
            let at = pull(at, (0.0, 10.0), cx);
            assert_eq!(view.read_with(cx, |v, _| v.frame().h), 454.0);
            POINTER.set(Some(Point::new(700.0, 500.0 - 3000.0 * away)));
            let at = pull(at, (0.0, 10.0), cx);
            assert_eq!(view.read_with(cx, |v, _| v.frame().h), 236.0);
            log.borrow_mut().clear();
            let_go(at, cx);
            assert_eq!(
                log.borrow_mut().pop(),
                Some(Signal::Sized(Some(Size::new(1320.0, 236.0))))
            );
            pull(at, (0.0, 90.0), cx);
            assert_eq!(view.read_with(cx, |v, _| v.frame().h), 236.0);
            assert!(log.borrow().is_empty());
            follow(&view, cx);
            let a = cx.debug_bounds("frame-a").expect("the first frame");
            assert_eq!(a.size, gpui::size(px(166.0), px(102.0)));

            press("history-reset", cx);
            assert!(editing(&view, cx));
            assert_eq!(view.read_with(cx, |v, _| v.frame()), start);
            assert_eq!(*log.borrow(), [Signal::Frame(start), Signal::Sized(None)]);
            follow(&view, cx);
            let a = cx.debug_bounds("frame-a").expect("the first frame");
            assert_eq!(a.size, gpui::size(px(CARD_W), px(CARD_H)));
            press("history-done", cx);
            assert!(!editing(&view, cx));
        }
    }

    #[gpui::test]
    fn a_side_edge_of_a_strip_follows_the_pointer_about_the_centre(cx: &mut TestAppContext) {
        let (view, log, cx) = open(items(), cx);
        let start = follow(&view, cx);
        press("history-resize", cx);
        POINTER.set(Some(Point::new(start.right(), 150.0)));
        let from = hold("grip-right", cx);
        POINTER.set(Some(Point::new(start.right() - 100.0, 190.0)));
        let at = pull(from, (-3.0, 0.0), cx);
        let narrow = Rect::new(196.0, 33.0, 1120.0, 262.0);
        assert_eq!(view.read_with(cx, |v, _| v.frame()), narrow);
        assert_eq!(narrow.right(), start.right() - 100.0);
        POINTER.set(Some(Point::new(4000.0, 190.0)));
        let at = pull(at, (0.0, 0.0), cx);
        assert_eq!(
            view.read_with(cx, |v, _| v.frame()),
            Rect::new(12.0, 33.0, 1488.0, 262.0)
        );
        POINTER.set(Some(Point::new(-4000.0, 190.0)));
        let at = pull(at, (1.0, 0.0), cx);
        let least = Rect::new(436.0, 33.0, 640.0, 262.0);
        assert_eq!(view.read_with(cx, |v, _| v.frame()), least);
        let_go(at, cx);
        assert_eq!(
            log.borrow_mut().pop(),
            Some(Signal::Sized(Some(Size::new(640.0, 262.0))))
        );
        follow(&view, cx);
        let a = cx.debug_bounds("frame-a").expect("the first frame");
        assert_eq!(a.size, gpui::size(px(CARD_W), px(CARD_H)));

        POINTER.set(None);
        let from = hold("grip-bottom", cx);
        let at = pull(from, (0.0, 30.0), cx);
        assert_eq!(
            view.read_with(cx, |v, _| v.frame()),
            Rect::new(436.0, 33.0, 640.0, 292.0)
        );
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(!editing(&view, cx));
        assert_eq!(
            log.borrow_mut().pop(),
            Some(Signal::Sized(Some(Size::new(640.0, 292.0))))
        );
        log.borrow_mut().clear();
        pull(at, (0.0, 30.0), cx);
        assert!(log.borrow().is_empty());
    }

    #[gpui::test]
    fn a_column_is_resized_from_its_free_edge_and_stays_centred(cx: &mut TestAppContext) {
        for position in [Position::Left, Position::Right] {
            let (view, log, cx) = open_at(items(), position, cx);
            let start = follow(&view, cx);
            assert_eq!(start.w, COLUMN_W);
            press("history-resize", cx);
            let (grip, own, away) = if position == Position::Left {
                ("grip-right", "grip-left", 1.0)
            } else {
                ("grip-left", "grip-right", -1.0)
            };
            assert!(cx.debug_bounds(own).is_none());
            assert!(cx.debug_bounds("grip-top").is_some());
            assert!(cx.debug_bounds("grip-bottom").is_some());
            POINTER.set(Some(Point::new(800.0, 500.0)));
            let from = hold(grip, cx);
            POINTER.set(Some(Point::new(800.0 + 60.0 * away, 500.0)));
            let at = pull(from, (0.0, 0.0), cx);
            let wide = resize::frame(&SCREEN, position, Some(Size::new(340.0, start.h)));
            assert_eq!(view.read_with(cx, |v, _| v.frame()), wide);
            let_go(at, cx);
            follow(&view, cx);
            let a = cx.debug_bounds("frame-a").expect("the first frame");
            let b = cx.debug_bounds("frame-b").expect("the second frame");
            assert_eq!(a.size, gpui::size(px(268.0), px(165.0)));
            assert_eq!(tall(a.left()), 36.0);
            assert_eq!(b.origin.x, a.origin.x);
            let step = tall(b.origin.y) - tall(a.origin.y);
            assert!((step - (165.0 + CARD_SPACE + CARD_FOOT + GAP)).abs() < 0.5);
            let filters = cx.debug_bounds("filters").expect("the filters are drawn");
            assert_eq!(tall(filters.size.width), 340.0 - 2.0 * PAD);
            for (frame, picture) in [(a, "picture-a"), (b, "picture-b")] {
                let picture = cx.debug_bounds(picture).expect("the picture is drawn");
                assert_eq!(picture, frame);
            }

            POINTER.set(Some(Point::new(800.0, 100.0)));
            let from = hold("grip-top", cx);
            POINTER.set(Some(Point::new(800.0, 150.0)));
            let at = pull(from, (0.0, 0.0), cx);
            let short = resize::frame(&SCREEN, position, Some(Size::new(340.0, start.h - 100.0)));
            assert_eq!(view.read_with(cx, |v, _| v.frame()), short);
            assert_eq!(short.y, start.y + 50.0);
            assert_eq!(short.bottom(), start.bottom() - 50.0);
            log.borrow_mut().clear();
            let_go(at, cx);
            assert_eq!(
                *log.borrow(),
                [Signal::Sized(Some(Size::new(340.0, start.h - 100.0)))]
            );
            press("history-reset", cx);
            assert_eq!(view.read_with(cx, |v, _| v.frame()), start);
            press("history-done", cx);
            assert!(!editing(&view, cx));
        }
    }

    fn long_items() -> Vec<Item> {
        let mut items = items();
        let first = &mut items[0].entry;
        first.at = NOW - 59 * 60;
        first.width = 1312;
        first.height = 844;
        first.app = Some(Source {
            bundle: "com.apple.TextEdit".into(),
            name: "TextEdit".into(),
        });
        items
    }

    #[test]
    fn the_selected_card_has_room_for_both_lines_and_a_spelled_restore() {
        use screepy_core::history::time::Age;

        let theme = Theme::resolve(&Config::default(), true);
        let m = &theme.m;
        let card = |size: Size, upright: bool| resize::card(resize::scale(size, upright)).0;
        let strip = resize::standard(&SCREEN, false);
        let column = resize::standard(&SCREEN, true);
        let low = resize::least(&SCREEN, false);
        let narrow = resize::least(&SCREEN, true);
        assert_eq!(
            (strip.h, column.w, low.h, narrow.w),
            (262.0, 280.0, 236.0, 238.0)
        );
        assert_eq!(card(strip, false), CARD_W);
        assert_eq!(card(column, true), CARD_W);
        assert_eq!(card(low, false), 166.0);
        assert_eq!(card(narrow, true), 166.0);
        let room = label_room(166.0);
        assert_eq!(room, 162.0);
        for t in [&EN, &TR] {
            let label = t.mac.hist_restore;
            for age in [
                Age::Now,
                Age::Seconds(59),
                Age::Minutes(59),
                Age::Hours(23),
                Age::Days(30),
            ] {
                let age = (t.mac.hist_ago)(age);
                let needs = wide(&age, m.size) + LABEL_SLACK;
                assert!(needs <= room, "{}: {age} {needs}", t.lang);
            }
            for line in [
                "1312 × 844 · TextEdit",
                "2560 × 1664 · Safari",
                "1470 × 956 · Finder",
            ] {
                let needs = wide(line, m.size_sm) + LABEL_SLACK;
                assert!(needs <= room, "{}: {line} {needs}", t.lang);
            }
            let long = wide("3024 × 1964 · Visual Studio Code", m.size_sm) + LABEL_SLACK;
            assert!(long <= label_room(CARD_W), "{}: {long}", t.lang);
            let button = restore_width(label, m.size_sm);
            for size in [(strip, false), (column, true)] {
                let card = card(size.0, size.1);
                assert!(restore_spelled(&theme, label, card), "{}", t.lang);
                assert!(button <= restore_room(&theme, card), "{}: {button}", t.lang);
            }
            for size in [(low, false), (narrow, true)] {
                let card = card(size.0, size.1);
                assert!(!restore_spelled(&theme, label, card), "{}", t.lang);
                assert!(RESTORE_SMALL <= restore_room(&theme, card), "{}", t.lang);
            }
        }
        for badge in ["0:07", "9:59", "59:59"] {
            assert!(
                wide(badge, m.size_sm) <= wide(BADGE_LONGEST, m.size_sm),
                "{badge}"
            );
        }
    }

    #[gpui::test]
    fn the_restore_button_is_spelled_out_until_the_card_is_narrow(cx: &mut TestAppContext) {
        for t in [&TR, &EN] {
            for position in [Position::Bottom, Position::Left] {
                let upright = position.upright();
                let what = format!("{} {position:?}", t.lang);
                let (view, log, cx) = open_in(long_items(), position, t, cx);
                let start = follow(&view, cx);
                assert_eq!(Size::of(&start), resize::standard(&SCREEN, upright));
                assert_eq!(selected(&view, cx).as_deref(), Some("a"));
                for narrow in [false, true] {
                    if narrow {
                        press("history-resize", cx);
                        assert!(cx.debug_bounds("restore-a").is_none());
                        POINTER.set(Some(Point::new(800.0, 500.0)));
                        let from = hold(if upright { "grip-right" } else { "grip-top" }, cx);
                        POINTER.set(Some(if upright {
                            Point::new(-4000.0, 500.0)
                        } else {
                            Point::new(800.0, 4000.0)
                        }));
                        let at = pull(from, (0.0, 0.0), cx);
                        let_go(at, cx);
                        POINTER.set(None);
                        let least = resize::least(&SCREEN, upright);
                        let now = Size::of(&follow(&view, cx));
                        assert_eq!((now.w == least.w, now.h == least.h), (upright, !upright));
                        press("history-done", cx);
                    }
                    let card = if narrow { 166.0 } else { CARD_W };
                    let button = cx.debug_bounds("restore-a").expect("the button is drawn");
                    let labels = cx.debug_bounds("labels-a").expect("the lines are drawn");
                    let frame = cx.debug_bounds("frame-a").expect("the card is drawn");
                    assert_eq!(tall(frame.size.width), card, "{what}");
                    if narrow {
                        assert_eq!(tall(button.size.width), RESTORE_SMALL, "{what}");
                    } else {
                        assert!(
                            tall(button.size.width) > 2.0 * RESTORE_PAD + RESTORE_GAP + 20.0,
                            "{what}"
                        );
                    }
                    assert_eq!(tall(button.size.height), RESTORE_HIGH, "{what}");
                    assert_eq!(
                        tall(button.right()),
                        tall(frame.right()) - restore_right(),
                        "{what}"
                    );
                    assert_eq!(
                        tall(button.bottom()),
                        tall(frame.bottom()) - RESTORE_INSET,
                        "{what}"
                    );
                    assert!(tall(button.left()) > tall(frame.left()), "{what}");
                    assert_eq!(tall(labels.size.width), label_room(card), "{what}");
                    assert_eq!(tall(labels.left()), tall(frame.left()) + FOOT_PAD);
                    assert!(tall(labels.top()) >= tall(frame.bottom()), "{what}");
                    log.borrow_mut().clear();
                    press("restore-a", cx);
                    assert_eq!(
                        log.borrow_mut().pop(),
                        Some(Signal::Act(Act::Restore("a".into()))),
                        "{what}"
                    );
                }
            }
        }
    }

    fn sharp_of(
        view: &gpui::Entity<HistoryView>,
        cx: &mut VisualTestContext,
    ) -> Vec<(String, u32)> {
        let mut held: Vec<(String, u32)> = view.read_with(cx, |v, _| {
            v.sharp
                .iter()
                .map(|(id, sharp)| (id.clone(), sharp.wide))
                .collect()
        });
        held.sort();
        held
    }

    fn give(
        view: &gpui::Entity<HistoryView>,
        id: &str,
        wide: u32,
        density: f64,
        cx: &mut VisualTestContext,
    ) {
        let sharp = Sharp {
            image: (wide > 0).then(|| render_image(RgbaImage::new(wide, wide * 8 / 13))),
            wide,
            density,
        };
        view.update_in(cx, |v, window, cx| {
            v.add_sharp(id.to_owned(), sharp, window, cx);
        });
        cx.run_until_parked();
    }

    #[gpui::test]
    fn an_enlarged_card_asks_for_a_sharper_picture(cx: &mut TestAppContext) {
        for position in [Position::Bottom, Position::Left] {
            let upright = position.upright();
            let (view, _log, cx) = open_at(items(), position, cx);
            follow(&view, cx);
            assert!(WANTS.take().is_empty(), "the thumbnail does at the default");
            assert!(sharp_of(&view, cx).is_empty());

            press("history-resize", cx);
            POINTER.set(Some(Point::new(800.0, 500.0)));
            let from = hold(if upright { "grip-right" } else { "grip-top" }, cx);
            POINTER.set(Some(if upright {
                Point::new(4000.0, 500.0)
            } else {
                Point::new(800.0, -4000.0)
            }));
            let at = pull(from, (0.0, 0.0), cx);
            follow(&view, cx);
            assert!(WANTS.take().is_empty(), "nothing is loaded during a drag");
            let_go(at, cx);
            POINTER.set(None);
            let most = Size::of(&follow(&view, cx));
            assert_eq!(if upright { most.w } else { most.h }, {
                let most = resize::most(&SCREEN, upright);
                if upright { most.w } else { most.h }
            });
            let frame = cx.debug_bounds("frame-a").expect("the card is drawn");
            assert_eq!(frame.size, gpui::size(px(520.0), px(320.0)));
            let wants = Signal::Sharpen {
                wants: vec![("a".into(), 416), ("b".into(), 448)],
                density: 5.0,
            };
            assert_eq!(WANTS.take(), [wants], "{position:?}");
            assert!(view.read_with(cx, |v, _| v.awaits("a") && v.awaits("b")));
            assert!(!view.read_with(cx, |v, _| v.awaits("c") || v.awaits("d")));

            give(&view, "a", 1040, 5.0, cx);
            give(&view, "b", 0, 5.0, cx);
            give(&view, "c", 1040, 5.0, cx);
            assert_eq!(
                sharp_of(&view, cx),
                [("a".to_owned(), 1040), ("b".to_owned(), 0)]
            );
            assert!(!view.read_with(cx, |v, _| v.awaits("a") || v.awaits("b")));
            let picture = cx.debug_bounds("picture-a").expect("the picture is drawn");
            assert_eq!(picture, cx.debug_bounds("frame-a").unwrap());
            cx.simulate_mouse_move(frame.center(), None, Modifiers::default());
            cx.run_until_parked();
            assert!(WANTS.take().is_empty(), "a card is asked about once");

            press("history-reset", cx);
            follow(&view, cx);
            assert!(sharp_of(&view, cx).is_empty(), "{position:?}");
            assert!(WANTS.take().is_empty());
            let picture = cx.debug_bounds("picture-a").expect("the picture is drawn");
            assert_eq!(picture.size, gpui::size(px(CARD_W), px(CARD_H)));
        }
    }

    #[gpui::test]
    fn a_step_larger_asks_again_and_keeps_the_better_picture(cx: &mut TestAppContext) {
        let (view, _log, cx) = open_at(items(), Position::Bottom, cx);
        follow(&view, cx);
        press("history-resize", cx);
        POINTER.set(Some(Point::new(700.0, 500.0)));
        let from = hold("grip-top", cx);
        POINTER.set(Some(Point::new(700.0, 500.0 - 64.0)));
        let at = pull(from, (0.0, -64.0), cx);
        let_go(at, cx);
        follow(&view, cx);
        let first = Signal::Sharpen {
            wants: vec![("a".into(), 416), ("b".into(), 448)],
            density: 3.0,
        };
        assert_eq!(WANTS.take(), [first]);
        give(&view, "a", 624, 3.0, cx);

        POINTER.set(Some(Point::new(700.0, 500.0)));
        let from = hold("grip-top", cx);
        POINTER.set(Some(Point::new(700.0, 500.0 - 64.0)));
        let at = pull(from, (0.0, -64.0), cx);
        let_go(at, cx);
        follow(&view, cx);
        let second = Signal::Sharpen {
            wants: vec![("a".into(), 624), ("b".into(), 448)],
            density: 4.0,
        };
        assert_eq!(WANTS.take(), [second]);
        give(&view, "b", 500, 3.0, cx);
        assert!(
            view.read_with(cx, |v, _| v.awaits("b")),
            "the later answer is due"
        );
        give(&view, "b", 832, 4.0, cx);
        give(&view, "a", 0, 4.0, cx);
        assert_eq!(
            sharp_of(&view, cx),
            [("a".to_owned(), 624), ("b".to_owned(), 832)]
        );
        assert!(!view.read_with(cx, |v, _| v.awaits("a") || v.awaits("b")));
        follow(&view, cx);
        assert!(WANTS.take().is_empty());
    }

    fn many(count: i64) -> Vec<Item> {
        (0..count)
            .map(|index| {
                let kind = if index % 2 == 0 {
                    Kind::Photo
                } else {
                    Kind::Video
                };
                Item {
                    entry: entry(&format!("k{index:02}"), kind, 3 + 60 * index),
                    present: true,
                }
            })
            .collect()
    }

    fn ids(which: impl Iterator<Item = i64>) -> Vec<String> {
        which.map(|index| format!("k{index:02}")).collect()
    }

    fn asked(density: f64) -> Vec<String> {
        let mut found = Vec::new();
        for signal in WANTS.take() {
            if let Signal::Sharpen { wants, density: at } = signal {
                assert_eq!(at, density);
                found.extend(wants.into_iter().map(|(id, _)| id));
            }
        }
        found
    }

    fn enlarged(upright: bool) -> Size {
        if upright {
            Size::new(592.0, resize::standard(&SCREEN, true).h)
        } else {
            Size::new(1320.0, 454.0)
        }
    }

    fn open_enlarged(
        position: Position,
        cx: &mut TestAppContext,
    ) -> (gpui::Entity<HistoryView>, &mut VisualTestContext) {
        let saved = enlarged(position.upright());
        let (view, _log, cx) = open_sized(many(24), position, Some(saved), 24, &EN, cx);
        let frame = follow(&view, cx);
        assert_eq!(Size::of(&frame), saved, "{position:?}");
        (view, cx)
    }

    fn hear(view: &gpui::Entity<HistoryView>, cx: &mut VisualTestContext) {
        view.update(cx, |v, cx| v.listen(cx));
        cx.run_until_parked();
    }

    fn wheel(view: &gpui::Entity<HistoryView>, by: f64, cx: &mut VisualTestContext) {
        let frame = view.read_with(cx, |v, _| v.frame());
        cx.simulate_event(gpui::ScrollEvent {
            position: point(px(frame.w / 2.0), px(frame.h / 2.0)),
            delta: gpui::ScrollDelta::Pixels(point(px(by), px(by))),
            ..Default::default()
        });
        cx.run_until_parked();
    }

    #[gpui::test]
    fn a_panel_opened_enlarged_asks_for_the_cards_in_view(cx: &mut TestAppContext) {
        for (position, near) in [(Position::Top, 5), (Position::Left, 6)] {
            let (view, cx) = open_enlarged(position, cx);
            assert!(WANTS.take().is_empty(), "nobody listens yet");
            assert!(!view.read_with(cx, |v, _| v.awaits("k00")));
            hear(&view, cx);
            let first = asked(5.0);
            assert_eq!(first, ids(0..near), "{position:?}");
            assert!(view.read_with(cx, |v, _| v.awaits("k00")));
            assert!(!view.read_with(cx, |v, _| v.awaits("k23")));

            follow(&view, cx);
            hear(&view, cx);
            cx.simulate_mouse_move(point(px(60.0), px(120.0)), None, Modifiers::default());
            cx.run_until_parked();
            assert!(WANTS.take().is_empty(), "a card is asked about once");

            for id in &first {
                give(&view, id, 1040, 5.0, cx);
            }
            follow(&view, cx);
            assert!(WANTS.take().is_empty(), "{position:?}");
            assert_eq!(sharp_of(&view, cx).len(), first.len());
        }
    }

    #[gpui::test]
    fn far_cards_are_asked_for_when_the_selection_reaches_them(cx: &mut TestAppContext) {
        for position in [Position::Top, Position::Left] {
            let (view, cx) = open_enlarged(position, cx);
            hear(&view, cx);
            let first = asked(5.0);
            let key = if position.upright() { "down" } else { "right" };
            for _ in 0..23 {
                cx.simulate_keystrokes(key);
            }
            assert_eq!(selected(&view, cx).as_deref(), Some("k23"));
            let later = asked(5.0);
            assert!(later.contains(&"k23".to_owned()), "{position:?}");
            let mut all = [first, later].concat();
            all.sort();
            assert_eq!(all, ids(0..24), "each card once, {position:?}");
            assert!(view.read_with(cx, |v, _| v.awaits("k23")));
            assert!(!view.read_with(cx, |v, _| v.awaits("k00")));
            give(&view, "k23", 1040, 5.0, cx);
            assert_eq!(sharp_of(&view, cx), [("k23".to_owned(), 1040)]);
            assert!(WANTS.take().is_empty());
        }
    }

    #[gpui::test]
    fn far_cards_are_asked_for_when_the_list_scrolls_to_them(cx: &mut TestAppContext) {
        for position in [Position::Top, Position::Left] {
            let (view, cx) = open_enlarged(position, cx);
            hear(&view, cx);
            let first = asked(5.0);
            wheel(&view, -40_000.0, cx);
            let later = asked(5.0);
            assert!(later.contains(&"k23".to_owned()), "{position:?}");
            assert!(later.iter().all(|id| !first.contains(id)), "{position:?}");
            assert!(view.read_with(cx, |v, _| v.awaits("k23")));
            wheel(&view, -40_000.0, cx);
            cx.simulate_mouse_move(point(px(60.0), px(120.0)), None, Modifiers::default());
            cx.run_until_parked();
            assert!(WANTS.take().is_empty(), "a card is asked about once");
        }
    }

    #[gpui::test]
    fn another_filter_asks_for_the_cards_it_brings_near(cx: &mut TestAppContext) {
        let (view, cx) = open_enlarged(Position::Top, cx);
        hear(&view, cx);
        assert_eq!(asked(5.0), ids(0..5));
        give(&view, "k01", 1040, 5.0, cx);
        cx.simulate_keystrokes("cmd-3");
        assert_eq!(
            view.read_with(cx, |v, _| v.model().filter()),
            Filter::Videos
        );
        assert_eq!(asked(5.0), ids([5, 7, 9].into_iter()));
        assert!(view.read_with(cx, |v, _| v.awaits("k03") && !v.awaits("k00")));
        cx.simulate_keystrokes("cmd-1");
        assert_eq!(asked(5.0), ids([0, 2, 4].into_iter()));
        assert_eq!(sharp_of(&view, cx), [("k01".to_owned(), 1040)]);
    }

    #[gpui::test]
    fn a_panel_at_its_default_size_asks_for_nothing(cx: &mut TestAppContext) {
        for position in [Position::Top, Position::Left] {
            let (view, _log, cx) = open_sized(many(24), position, None, 24, &EN, cx);
            follow(&view, cx);
            hear(&view, cx);
            let key = if position.upright() { "down" } else { "right" };
            for _ in 0..23 {
                cx.simulate_keystrokes(key);
            }
            assert_eq!(selected(&view, cx).as_deref(), Some("k23"));
            wheel(&view, 40_000.0, cx);
            cx.simulate_keystrokes("cmd-3 cmd-1");
            assert!(WANTS.take().is_empty(), "{position:?}");
            assert!(sharp_of(&view, cx).is_empty());
            assert!(!view.read_with(cx, |v, _| v.awaits("k00") || v.awaits("k23")));
        }
    }

    fn outermost(edge: Edge, w: f64, h: f64) -> ((f64, f64), (f64, f64)) {
        match edge {
            Edge::Top => ((w / 2.0, 0.0), (0.0, 30.0)),
            Edge::Bottom => ((w / 2.0, h - 0.1), (0.0, -30.0)),
            Edge::Left => ((0.0, h / 2.0), (30.0, 0.0)),
            Edge::Right => ((w - 0.1, h / 2.0), (-30.0, 0.0)),
        }
    }

    #[gpui::test]
    fn every_outermost_row_and_column_belongs_to_the_panel(cx: &mut TestAppContext) {
        for position in Position::ALL {
            let (view, log, cx) = open_at(items(), position, cx);
            let start = follow(&view, cx);
            let (w, h) = (start.w, start.h);
            let rim = [
                (0.0, 0.0),
                (w / 2.0, 0.0),
                (w - 0.1, 0.0),
                (0.0, h / 2.0),
                (w - 0.1, h / 2.0),
                (0.0, h - 0.1),
                (w / 2.0, h - 0.1),
                (w - 0.1, h - 0.1),
            ];
            for editing_now in [false, true] {
                if editing_now {
                    press("history-resize", cx);
                }
                for (x, y) in rim {
                    cx.simulate_click(point(px(x), px(y)), Modifiers::default());
                    cx.run_until_parked();
                    let left = log.borrow().iter().any(|signal| {
                        matches!(
                            signal,
                            Signal::Close | Signal::Left | Signal::Act(_) | Signal::Menu(_)
                        )
                    });
                    assert!(!left, "{position:?} {x} {y}: {:?}", log.borrow());
                    assert_eq!(editing(&view, cx), editing_now, "{position:?} {x} {y}");
                    assert_eq!(view.read_with(cx, |v, _| v.frame()), start);
                }
            }
            for edge in resize::edges(position) {
                let (spot, by) = outermost(edge, w, h);
                let from = hold_at(point(px(spot.0), px(spot.1)), cx);
                let at = pull(from, by, cx);
                let pulled = view.read_with(cx, |v, _| v.frame());
                assert_ne!(Size::of(&pulled), Size::of(&start), "{position:?} {edge:?}");
                let_go(at, cx);
                assert!(editing(&view, cx));
                press("history-reset", cx);
                assert_eq!(follow(&view, cx), start);
            }
            let own = Edge::of(position);
            let (spot, by) = outermost(own, w, h);
            let from = hold_at(point(px(spot.0), px(spot.1)), cx);
            let at = pull(from, by, cx);
            let_go(at, cx);
            assert_eq!(view.read_with(cx, |v, _| v.frame()), start, "{position:?}");
            assert!(editing(&view, cx));
            assert!(!log.borrow().contains(&Signal::Close));
        }
    }
}
