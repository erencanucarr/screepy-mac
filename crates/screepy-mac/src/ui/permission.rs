use std::rc::Rc;

use gpui::{
    AnyWindowHandle, App, AppContext, Bounds, Context, FontWeight, IntoElement, ParentElement,
    Render, SharedString, Styled, TitlebarOptions, Window, WindowBounds, WindowKind, WindowOptions,
    div, size,
};
use screepy_core::i18n::Strings;
use screepy_core::theme::Theme;

use super::style::{color, px};
use super::widgets::push_button;

pub enum Choice {
    Settings,
    Retry,
    Quit,
}

pub type OnChoice = Rc<dyn Fn(Choice, &mut Window, &mut App)>;

pub struct PermissionView {
    theme: Rc<Theme>,
    t: &'static Strings,
    on_choice: OnChoice,
}

impl Render for PermissionView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme.as_ref();
        let words = &self.t.mac;
        let button = |id: &'static str, label: &str, primary: bool, choice: fn() -> Choice| {
            let on_choice = self.on_choice.clone();
            push_button(id, label, primary, t, move |_, window, cx| {
                on_choice(choice(), window, cx);
            })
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
                    .child(words.perm_title),
            )
            .child(div().child(words.perm_body))
            .child(
                div()
                    .text_color(color(t.c("dim")))
                    .child(words.perm_restart),
            )
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.0))
                    .child(button("permission-quit", words.perm_quit, false, || {
                        Choice::Quit
                    }))
                    .child(button("permission-retry", words.perm_retry, false, || {
                        Choice::Retry
                    }))
                    .child(button("permission-settings", words.perm_open, true, || {
                        Choice::Settings
                    })),
            )
    }
}

pub fn options(title: &str, cx: &App) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(gpui::px(520.0), gpui::px(250.0)),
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
    on_choice: OnChoice,
    cx: &mut App,
) -> gpui::Task<anyhow::Result<AnyWindowHandle>> {
    let options = options(t.app, cx);
    cx.spawn(async move |cx| {
        let handle = cx
            .open_window(options, move |_, cx| {
                cx.new(|_| PermissionView {
                    theme,
                    t,
                    on_choice,
                })
            })
            .await?;
        Ok(handle.into())
    })
}
