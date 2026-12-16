use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyView, App, AppContext, ClickEvent, Context, Div, FontWeight, Hsla, InteractiveElement,
    IntoElement, ParentElement, Render, SharedString, Stateful, StatefulInteractiveElement, Styled,
    Window, div, svg,
};
use screepy_core::theme::Theme;

use super::assets;
use super::style::{color, px, shadow, swatch_edge};

// ---- tooltip

pub struct Tip {
    text: SharedString,
    keys: SharedString,
    theme: Rc<Theme>,
}

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let t = &self.theme;
        let mut row = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(8.0))
            .py(px(5.0))
            .rounded(px(t.m.radius))
            .bg(color(t.c("tipBg")))
            .border_1()
            .border_color(color(t.c("tipEdge")))
            .text_size(px(t.m.size_sm))
            .font_family(SharedString::from(t.family.clone()))
            .text_color(color(t.c("tipText")))
            .child(self.text.clone());
        if !self.keys.is_empty() {
            row = row.child(
                div()
                    .text_color(color(t.c("tipKey")))
                    .child(self.keys.clone()),
            );
        }
        div().pt(px(6.0)).child(row)
    }
}

pub fn tip(
    text: &str,
    keys: &str,
    theme: &Rc<Theme>,
) -> impl Fn(&mut Window, &mut App) -> AnyView + use<> {
    let (text, keys) = (
        SharedString::from(text.to_owned()),
        SharedString::from(keys.to_owned()),
    );
    let theme = theme.clone();
    move |_, cx| {
        let (text, keys, theme) = (text.clone(), keys.clone(), theme.clone());
        cx.new(|_| Tip { text, keys, theme }).into()
    }
}

// ---- toolbar

pub fn toolbar(t: &Theme) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(t.m.group_gap))
        .p(px(t.m.bar_pad))
        .rounded(px(t.m.bar_radius))
        .bg(color(t.c("bar")))
        .border_1()
        .border_color(color(t.c("barEdge")))
        .shadow(shadow(t, 1.0))
        .occlude()
}

pub fn group(t: &Theme) -> Div {
    div().flex().items_center().gap(px(t.m.gap))
}

pub fn separator(t: &Theme) -> Div {
    div().w(px(1.0)).h(px(t.m.btn - 12.0)).bg(color(t.c("sep")))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Plain,
    Accent,
    Danger,
}

#[derive(Default)]
pub struct ToolButton<'a> {
    pub id: gpui::SharedString,
    pub icon: &'a str,
    pub label: &'a str,
    pub tip: &'a str,
    pub keys: &'a str,
    pub active: bool,
    pub wide: bool,
    pub tone: Tone,
    pub disabled: bool,
}

pub fn tool_button(
    b: &ToolButton<'_>,
    theme: &Rc<Theme>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let t = theme.as_ref();
    let ink = color(t.c(match (b.active, b.tone) {
        (true, _) => "activeText",
        (false, Tone::Accent) => "accent",
        (false, _) => "text",
    }));
    let hot = color(t.c("hot"));
    let danger = b.tone == Tone::Danger;
    let hover = color(t.c("hover"));
    let press = color(t.c("press"));
    let mut button = div()
        .id(b.id.clone())
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .h(px(t.m.btn))
        .min_w(px(t.m.btn))
        .rounded(px(t.m.btn_radius))
        .text_color(ink)
        .child(
            svg()
                .path(assets::icon(b.icon))
                .size(px(t.m.icon))
                .text_color(ink),
        );
    if b.wide || !b.label.is_empty() {
        button = button.px(px(if b.wide { 13.0 } else { 8.0 }));
    }
    if !b.label.is_empty() {
        button = button.child(
            div()
                .text_size(px(t.m.size + 1.5))
                .font_weight(FontWeight::SEMIBOLD)
                .child(SharedString::from(b.label.to_owned())),
        );
    }
    if b.disabled {
        return button
            .opacity(t.m.disabled as f32)
            .tooltip(tip(b.tip, b.keys, theme))
            .tooltip_show_delay(Duration::from_millis(u64::from(t.m.tip_delay)));
    }
    if b.active {
        button = button.bg(color(t.c("active")));
    } else {
        button = button
            .hover(move |s| {
                let s = s.bg(hover);
                if danger { s.text_color(hot) } else { s }
            })
            .active(move |s| s.bg(press));
    }
    button
        .on_click(on_click)
        .tooltip(tip(b.tip, b.keys, theme))
        .tooltip_show_delay(Duration::from_millis(u64::from(t.m.tip_delay)))
}

pub fn pill(label: impl Into<SharedString>, t: &Theme) -> Div {
    div()
        .flex()
        .items_center()
        .h(px(22.0))
        .px(px(8.0))
        .rounded(px(11.0))
        .bg(color(t.c("pill")))
        .text_color(color(t.c("pillText")))
        .text_size(px(t.m.size_sm))
        .font_weight(FontWeight::SEMIBOLD)
        .whitespace_nowrap()
        .child(label.into())
}

pub fn push_button(
    id: &'static str,
    label: &str,
    primary: bool,
    t: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let (bg, ink) = if primary {
        (color(t.c("accent")), color(t.c("ground")))
    } else {
        (color(t.c("hover")), color(t.c("text")))
    };
    let press = color(t.c("press"));
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(t.m.btn))
        .px(px(14.0))
        .rounded(px(t.m.btn_radius))
        .bg(bg)
        .text_color(ink)
        .text_size(px(t.m.size + 1.0))
        .font_weight(FontWeight::SEMIBOLD)
        .border_1()
        .border_color(color(t.c("edge")))
        .active(move |s| s.bg(press))
        .child(SharedString::from(label.to_owned()))
        .on_click(on_click)
}

// ---- editor widgets

pub struct Swatch<'a> {
    pub id: SharedString,
    pub fill: Hsla,
    pub on: bool,
    pub icon: Option<(&'a str, Hsla)>,
    pub tip: &'a str,
    pub keys: &'a str,
}

pub fn swatch(
    s: &Swatch<'_>,
    theme: &Rc<Theme>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let t = theme.as_ref();
    let size = t.m.swatch;
    let mut chip = div()
        .flex()
        .items_center()
        .justify_center()
        .w(px(size))
        .h(px(size))
        .rounded(px(t.m.radius_sm))
        .bg(s.fill)
        .border_1()
        .border_color(swatch_edge(s.fill, t));
    if let Some((name, tint)) = s.icon {
        chip = chip.child(
            svg()
                .path(assets::icon(name))
                .size(px(12.0))
                .text_color(tint),
        );
    }
    let mut ring = div()
        .flex()
        .items_center()
        .justify_center()
        .w(px(size + 6.0))
        .h(px(size + 6.0))
        .rounded(px(t.m.radius_sm + 3.0))
        .child(chip);
    if s.on {
        ring = ring.border(px(1.5)).border_color(color(t.c("swatchRing")));
    }
    div()
        .id(s.id.clone())
        .flex()
        .items_center()
        .justify_center()
        .w(px(size + 10.0))
        .h(px(t.m.btn))
        .child(ring)
        .on_click(on_click)
        .tooltip(tip(s.tip, s.keys, theme))
        .tooltip_show_delay(Duration::from_millis(u64::from(t.m.tip_delay)))
}

pub fn size_dot(
    id: SharedString,
    size: f64,
    active: bool,
    fill: Hsla,
    label: &str,
    theme: &Rc<Theme>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let t = theme.as_ref();
    let d = (t.m.btn - 12.0).min(3.0 + size * 1.25);
    let hover = color(t.c("hover"));
    let mut button = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .w(px(t.m.btn - 4.0))
        .h(px(t.m.btn))
        .rounded(px(t.m.btn_radius))
        .child(
            div()
                .w(px(d))
                .h(px(d))
                .rounded(px(d / 2.0))
                .bg(fill)
                .border_1()
                .border_color(swatch_edge(fill, t)),
        );
    if active {
        button = button.bg(color(t.c("active")));
    } else {
        button = button.hover(move |s| s.bg(hover));
    }
    button
        .on_click(on_click)
        .tooltip(tip(label, "", theme))
        .tooltip_show_delay(Duration::from_millis(u64::from(t.m.tip_delay)))
}

pub fn nudge(
    id: &'static str,
    plus: bool,
    enabled: bool,
    label: &str,
    keys: &str,
    theme: &Rc<Theme>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let t = theme.as_ref();
    let ink = color(t.c("text"));
    let hover = color(t.c("hover"));
    let mut sign = div().relative().w(px(9.0)).h(px(9.0)).child(
        div()
            .absolute()
            .left_0()
            .top(px(3.75))
            .w(px(9.0))
            .h(px(1.5))
            .bg(ink),
    );
    if plus {
        sign = sign.child(
            div()
                .absolute()
                .top_0()
                .left(px(3.75))
                .w(px(1.5))
                .h(px(9.0))
                .bg(ink),
        );
    }
    let button = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .w(px(t.m.btn - 10.0))
        .h(px(t.m.btn))
        .rounded(px(t.m.btn_radius))
        .child(sign)
        .tooltip(tip(label, keys, theme))
        .tooltip_show_delay(Duration::from_millis(u64::from(t.m.tip_delay)));
    if enabled {
        button.hover(move |s| s.bg(hover)).on_click(on_click)
    } else {
        button.opacity(t.m.disabled as f32)
    }
}

pub fn size_value(text: String, width: f64, t: &Theme) -> Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .w(px(width))
        .h(px(t.m.btn))
        .text_size(px(t.m.size_sm))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(color(t.c("text")))
        .child(SharedString::from(text))
}
