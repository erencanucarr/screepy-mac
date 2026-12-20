use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, App, ClickEvent, Context, DisplayId, Div, FocusHandle,
    FontWeight, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, ObjectFit,
    ParentElement, Render, RenderImage, ScrollHandle, SharedString, Stateful,
    StatefulInteractiveElement, Styled, StyledImage, Subscription, Window,
    WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions, div, ease_in_out, img,
    point, svg,
};
use screepy_core::config::Position;
use screepy_core::geom::Rect;
use screepy_core::history::panel::{
    self, Act, CARD_H, CARD_W, COLUMN_W, GAP, ICON, Item, MenuCmd, MenuItem, Model, Mods, Outcome,
    PAD, RADIUS, RISE,
};
use screepy_core::history::{self, Filter, THUMB_DENSITY, time};
use screepy_core::i18n::Strings;
use screepy_core::result_card::COPIED_MS;
use screepy_core::theme::Theme;
use screepy_core::ui::anim::out_cubic;

use super::assets;
use super::style::{bounds, color, px, shadow};
use super::widgets;

const HEADER: f64 = 46.0;
const FOOTER: f64 = 30.0;
const FOOTER_COLUMN: f64 = 46.0;
const CARD_FOOT: f64 = 32.0;
const CARD_SPACE: f64 = 6.0;
const CARD_TALL: f64 = CARD_H + CARD_SPACE + CARD_FOOT;
const STRIP_TOP: f64 = 6.0;
const CARD_RADIUS: f64 = 10.0;
const TOOL: f64 = 24.0;
const FILTER_KEYS: [&str; 4] = ["⌘1", "⌘2", "⌘3", "⌘4"];

#[derive(Clone, Debug, PartialEq)]
pub enum Signal {
    Act(Act),
    Menu(Vec<MenuItem>),
    Restyle,
    Left,
    Close,
}

pub type OnSignal = Rc<dyn Fn(Signal, &mut App)>;

pub struct Picture {
    pub image: Arc<RenderImage>,
    pub pixels: (u32, u32),
}

pub type Pictures = HashMap<String, Picture>;
pub type Icons = HashMap<String, Arc<RenderImage>>;

pub struct Setup {
    pub items: Vec<Item>,
    pub pictures: Pictures,
    pub icons: Icons,
    pub hours: u32,
    pub position: Position,
    pub now: i64,
    pub theme: Rc<Theme>,
    pub t: &'static Strings,
    pub on: OnSignal,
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
    icons: Icons,
    theme: Rc<Theme>,
    t: &'static Strings,
    hours: u32,
    position: Position,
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
            icons: setup.icons,
            theme: setup.theme,
            t: setup.t,
            hours: setup.hours,
            position: setup.position,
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
        if cmd == MenuCmd::Clear {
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

    fn thumb(&self, item: &Item, selected: bool, hovered: bool, cx: &mut Context<Self>) -> Div {
        let t = self.theme.as_ref();
        let entry = &item.entry;
        let id = entry.id.as_str();
        let fast = millis(t.m.anim_fast);
        let fade = if item.present { 1.0 } else { 0.3 };
        let mut frame = div()
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(px(CARD_W))
            .h(px(CARD_H))
            .rounded(px(CARD_RADIUS))
            .overflow_hidden()
            .bg(color(t.c("ground").with_alpha(0.62)))
            .debug_selector(|| format!("frame-{id}"));
        frame = match self.pictures.get(id) {
            Some(picture) => {
                let slot = panel::slot(picture.pixels, THUMB_DENSITY);
                let image = img(picture.image.clone()).debug_selector(|| format!("picture-{id}"));
                let image = if slot.cover {
                    image
                        .w(px(CARD_W))
                        .h(px(CARD_H))
                        .aspect_ratio((CARD_W / CARD_H) as f32)
                        .object_fit(ObjectFit::Cover)
                        .rounded(px(CARD_RADIUS))
                } else {
                    image.w(px(slot.w)).h(px(slot.h)).rounded(px(3.0))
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
                .left(px(6.0))
                .bottom(px(6.0))
                .flex()
                .items_center()
                .gap(px(4.0))
                .h(px(20.0))
                .px(px(6.0))
                .rounded(px(10.0))
                .bg(color(t.c("pill")))
                .text_color(ink)
                .text_size(px(t.m.size_sm))
                .font_weight(FontWeight::SEMIBOLD)
                .child(
                    svg()
                        .path(assets::icon(icon))
                        .size(px(12.0))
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
                    .right(px(5.0))
                    .bottom(px(5.0))
                    .child(img(icon.clone()).w(px(ICON)).h(px(ICON))),
            );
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
                    .text_color(color(t.c(if item.present { "dim" } else { "hot" })))
                    .child(name(detail)),
            );
        let mut foot = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .w(px(CARD_W))
            .h(px(CARD_FOOT))
            .px(px(2.0))
            .child(labels);
        if selected && item.present {
            let press = color(t.c("accent").with_alpha(0.8));
            let restore = div()
                .id(name(format!("restore-{id}")))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(5.0))
                .h(px(24.0))
                .px(px(9.0))
                .rounded(px(t.m.btn_radius))
                .bg(color(t.c("accent")))
                .text_color(color(t.c("ground")))
                .text_size(px(t.m.size_sm))
                .font_weight(FontWeight::SEMIBOLD)
                .whitespace_nowrap()
                .active(move |s| s.bg(press))
                .child(words.mac.hist_restore)
                .child(div().opacity(0.75).child("↩"))
                .on_click(cx.listener({
                    let id = id.clone();
                    move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.run(&id, MenuCmd::Restore, cx);
                    }
                }));
            foot = foot.child(restore.with_animation(
                name(format!("restore-in-{id}")),
                Animation::new(millis(t.m.anim_fast)),
                |button, shown| button.opacity(shown),
            ));
        }

        let body = div()
            .id(name(format!("card-{id}")))
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(CARD_SPACE))
            .w(px(CARD_W))
            .cursor_pointer()
            .on_hover(cx.listener({
                let id = id.clone();
                move |this, hovered: &bool, _, cx| {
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

        let run = t.m.anim;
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
                            card.h(px(CARD_TALL * left)).mb(pull)
                        } else {
                            card.w(px(CARD_W * left)).mr(pull)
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
        let inner = COLUMN_W - 2.0 * PAD;
        if upright {
            row = row.flex_wrap().w(px(inner));
        }
        for filter in Filter::ALL {
            let on = self.model.filter() == filter;
            let label = self.t.mac.hist_filters[filter.index()];
            let mut pill = div()
                .id(("filter", filter.index()))
                .flex()
                .items_center()
                .gap(px(5.0))
                .h(px(24.0))
                .px(px(10.0))
                .rounded(px(7.0))
                .whitespace_nowrap()
                .font_weight(if on {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                });
            pill = if upright {
                pill.justify_center()
                    .w(px((inner - 6.0) / 2.0))
                    .px(px(6.0))
                    .child(div().min_w(px(0.0)).truncate().child(label))
            } else {
                pill.child(label)
            };
            pill = pill.child(
                div()
                    .text_size(px(t.m.size_sm))
                    .opacity(0.65)
                    .child(name(self.model.count(filter).to_string())),
            );
            pill = if on {
                pill.bg(color(t.c("active")))
                    .text_color(color(t.c("activeText")))
            } else {
                pill.text_color(color(t.c("dim")))
                    .hover(move |s| s.bg(hover).text_color(text))
            };
            row = row.child(
                pill.on_click(cx.listener(move |this, _, _, cx| this.filter(filter, cx)))
                    .tooltip(widgets::tip(
                        label,
                        FILTER_KEYS[filter.index()],
                        &self.theme,
                    ))
                    .tooltip_show_delay(millis(t.m.tip_delay)),
            );
        }
        row
    }

    fn header(&self, cx: &mut Context<Self>) -> Div {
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
        let title = div()
            .flex_1()
            .min_w(px(0.0))
            .flex()
            .items_center()
            .gap(px(8.0))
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
        let actions = div()
            .flex()
            .items_center()
            .justify_end()
            .gap(px(t.m.gap))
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
            ));
        let bar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(12.0))
            .h(px(HEADER))
            .pl(px(PAD))
            .pr(px(PAD - 6.0))
            .child(title);
        if self.position.upright() {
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
                            .text_color(color(t.c("dim"))),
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
                        .text_color(color(t.c("dim")))
                        .child(name((words.mac.hist_empty_body)(time::kept(self.hours)))),
                );
        } else {
            note = note.child(
                div()
                    .text_color(color(t.c("dim")))
                    .child(words.mac.hist_none),
            );
        }
        note
    }

    fn footer(&self) -> Div {
        let t = self.theme.as_ref();
        let count = (self.t.mac.hist_count)(self.model.total(), time::kept(self.hours));
        let bar = div()
            .flex()
            .flex_none()
            .px(px(PAD))
            .border_t_1()
            .border_color(color(t.c("sep").with_alpha(0.5)))
            .text_size(px(t.m.size_sm))
            .text_color(color(t.c("dim")));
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
                        .opacity(0.8)
                        .child(self.t.mac.hist_hint_column),
                );
        }
        bar.items_center()
            .gap(px(16.0))
            .h(px(FOOTER))
            .child(div().flex_none().whitespace_nowrap().child(name(count)))
            .child(div().flex_1())
            .child(
                div()
                    .min_w(px(0.0))
                    .truncate()
                    .opacity(0.8)
                    .child(self.t.mac.hist_hint),
            )
    }
}

impl Render for HistoryView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
            t.c("raised").with_alpha(0.58)
        } else {
            t.c("bar")
        };
        div()
            .id("history")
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
            .border_color(color(t.c("barEdge")))
            .font_family(SharedString::from(t.family.clone()))
            .text_size(px(t.m.size))
            .text_color(color(t.c("text")))
            .child(content)
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use std::cell::RefCell;

    use gpui::{Modifiers, TestAppContext, VisualTestContext};
    use image::RgbaImage;
    use screepy_core::config::Config;
    use screepy_core::history::{App as Source, Entry, Kind};
    use screepy_core::i18n::EN;

    use super::*;
    use crate::ui::card::render_image;

    type Log = Rc<RefCell<Vec<Signal>>>;

    const NOW: i64 = 1_800_000_000;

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
        let log: Log = Rc::new(RefCell::new(Vec::new()));
        let seen = log.clone();
        let on: OnSignal = Rc::new(move |signal, _| seen.borrow_mut().push(signal));
        let theme = Rc::new(Theme::resolve(&Config::default(), true));
        let pictures = items
            .iter()
            .take(2)
            .zip([(416, 256), (448, 304)])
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
            now: NOW,
            theme,
            t: &EN,
            on,
        };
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
}
