use std::rc::Rc;

use gpui::{
    App, AppContext, Bounds, Context, FontWeight, IntoElement, ParentElement, Render, SharedString,
    Styled, TitlebarOptions, Window, WindowBounds, WindowHandle, WindowKind, WindowOptions, div,
    size,
};
use screepy_core::i18n::Strings;
use screepy_core::takeover::{self, Owner, ROWS, Stage};
use screepy_core::theme::Theme;

use super::style::{color, px};
use super::widgets::push_button;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    OpenSettings,
    Assign,
    Later,
    Done,
}

pub type OnAction = Rc<dyn Fn(Action, &mut Window, &mut App)>;

pub struct ShortcutsView {
    theme: Rc<Theme>,
    t: &'static Strings,
    owners: [Owner; 3],
    on_action: OnAction,
}

impl ShortcutsView {
    pub fn owners(&self) -> [Owner; 3] {
        self.owners
    }

    pub fn show(&mut self, owners: [Owner; 3], cx: &mut Context<Self>) {
        if self.owners != owners {
            self.owners = owners;
            cx.notify();
        }
    }
}

fn owner_index(owner: Owner) -> usize {
    match owner {
        Owner::Mac => 0,
        Owner::Free => 1,
        Owner::Screepy => 2,
    }
}

impl Render for ShortcutsView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme.as_ref();
        let words = &self.t.mac;
        let stage = takeover::stage(&self.owners);
        let (title, body) = match stage {
            Stage::Mac => (words.keys_mac_title, words.keys_mac_body),
            Stage::Free => (words.keys_free_title, words.keys_free_body),
            Stage::Taken => (words.keys_taken_title, words.keys_taken_body),
        };
        let button = |id: &'static str, label: &str, primary: bool, action: Action| {
            let on_action = self.on_action.clone();
            push_button(id, label, primary, t, move |_, window, cx| {
                on_action(action, window, cx);
            })
        };
        let rows = ROWS
            .iter()
            .zip(self.owners)
            .enumerate()
            .map(|(i, (row, owner))| {
                let (pill, ink) = match owner {
                    Owner::Mac => (t.c("hot"), t.c("hot")),
                    Owner::Free => (t.c("dim"), t.c("dim")),
                    Owner::Screepy => (t.c("ok"), t.c("ok")),
                };
                let mut line = div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .px(px(12.0))
                    .py(px(8.0))
                    .child(
                        div()
                            .w(px(52.0))
                            .font_family(SharedString::from(t.mono.clone()))
                            .text_color(color(t.c("bright")))
                            .child(row.shortcut().symbols()),
                    )
                    .child(div().flex_1().child(words.keys_rows[i]))
                    .child(
                        div()
                            .px(px(9.0))
                            .py(px(2.0))
                            .rounded(px(t.m.radius_sm))
                            .border_1()
                            .border_color(color(pill).opacity(0.45))
                            .bg(color(pill).opacity(0.12))
                            .text_color(color(ink))
                            .text_size(px(t.m.size_sm))
                            .child(words.keys_owners[owner_index(owner)]),
                    );
                if i > 0 {
                    line = line.border_t_1().border_color(color(t.c("rule")));
                }
                line
            });
        let footer = match stage {
            Stage::Mac => div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(button(
                    "shortcuts-open",
                    words.keys_open,
                    true,
                    Action::OpenSettings,
                ))
                .child(
                    div()
                        .text_color(color(t.c("dim")))
                        .text_size(px(t.m.size_sm + 1.0))
                        .child(words.keys_waiting),
                ),
            Stage::Free => div()
                .flex()
                .justify_end()
                .gap(px(8.0))
                .child(button(
                    "shortcuts-later",
                    words.keys_later,
                    false,
                    Action::Later,
                ))
                .child(button(
                    "shortcuts-assign",
                    words.keys_assign,
                    true,
                    Action::Assign,
                )),
            Stage::Taken => div().flex().justify_end().child(button(
                "shortcuts-done",
                words.keys_done,
                true,
                Action::Done,
            )),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .p(px(22.0))
            .bg(color(t.c("ground")))
            .text_color(color(t.c("text")))
            .font_family(SharedString::from(t.family.clone()))
            .text_size(px(t.m.size + 1.0))
            .child(
                div()
                    .text_size(px(t.m.size + 4.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(color(t.c("bright")))
                    .child(title),
            )
            .child(div().text_color(color(t.c("dim"))).child(body))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .rounded(px(t.m.radius))
                    .border_1()
                    .border_color(color(t.c("rule")))
                    .bg(color(t.c("raised")))
                    .children(rows),
            )
            .child(div().flex_1())
            .child(footer)
    }
}

pub fn options(title: &str, cx: &App) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(gpui::px(520.0), gpui::px(340.0)),
            cx,
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some(SharedString::from(title.to_owned())),
            ..Default::default()
        }),
        focus: true,
        show: true,
        kind: WindowKind::Normal,
        is_resizable: false,
        is_minimizable: false,
        ..Default::default()
    }
}

pub fn open(
    theme: Rc<Theme>,
    t: &'static Strings,
    owners: [Owner; 3],
    on_action: OnAction,
    cx: &mut App,
) -> gpui::Task<anyhow::Result<WindowHandle<ShortcutsView>>> {
    let options = options(t.mac.menu_shortcuts.trim_end_matches('…'), cx);
    cx.spawn(async move |cx| {
        let handle = cx
            .open_window(options, move |_, cx| {
                cx.new(|_| ShortcutsView {
                    theme,
                    t,
                    owners,
                    on_action,
                })
            })
            .await?;
        Ok(handle)
    })
}
