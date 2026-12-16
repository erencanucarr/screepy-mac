#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("spike2_overlay runs on macOS only");
}

#[cfg(target_os = "macos")]
fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    mac::run();
}

#[cfg(target_os = "macos")]
mod mac {
    use gpui::{
        App, AppContext, Context, DisplayId, FocusHandle, InteractiveElement, IntoElement,
        KeyDownEvent, MouseButton, MouseDownEvent, ParentElement, Render, SharedString, Styled,
        TaskExt, Window, div, px, rgba,
    };
    use objc2::MainThreadMarker;
    use screepy_mac::platform::window;
    use screepy_mac::ui::application;
    use screepy_mac::ui::panel::overlay_options;

    const KEPT: usize = 12;

    struct Probe {
        display: DisplayId,
        focus: FocusHandle,
        lines: Vec<SharedString>,
    }

    fn describe(win: &Window) -> String {
        let Some(mtm) = MainThreadMarker::new() else {
            return "not on the main thread".into();
        };
        match window::native(win, mtm) {
            Ok(native) => format!(
                "windowNumber {} frame {:?} style {:?} level {} key {} click-through {} frontmost app {}",
                window::number(&native),
                window::frame(&native),
                native.styleMask(),
                window::level(&native),
                window::is_key(&native),
                window::click_through(&native),
                window::frontmost_app().unwrap_or_else(|| "?".into())
            ),
            Err(e) => format!("no NSWindow: {e:#}"),
        }
    }

    impl Probe {
        fn note(&mut self, text: String, cx: &mut Context<Self>) {
            println!("{:?}: {text}", self.display);
            self.lines.push(text.into());
            if self.lines.len() > KEPT {
                self.lines.remove(0);
            }
            cx.notify();
        }

        fn key(&mut self, event: &KeyDownEvent, win: &mut Window, cx: &mut Context<Self>) {
            let key = event.keystroke.key.as_str();
            let native = MainThreadMarker::new().and_then(|mtm| window::native(&*win, mtm).ok());
            match (key, native) {
                ("escape", _) => {
                    println!("{:?}: escape, quitting", self.display);
                    cx.quit();
                    return;
                }
                ("t", Some(native)) => {
                    window::set_click_through(&native, !window::click_through(&native));
                }
                ("l", Some(native)) => {
                    let raised = window::level(&native) == window::LEVEL_SCREEN_SAVER;
                    window::set_level(
                        &native,
                        if raised {
                            window::LEVEL_POP_UP
                        } else {
                            window::LEVEL_SCREEN_SAVER
                        },
                    );
                }
                ("f", Some(native)) => {
                    window::fill_screen(&native);
                }
                _ => {}
            }
            let state = describe(win);
            self.note(format!("key {key}: {state}"), cx);
        }
    }

    impl Render for Probe {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .track_focus(&self.focus)
                .on_key_down(cx.listener(Self::key))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, event: &MouseDownEvent, _, cx| {
                        this.note(format!("click at {:?}", event.position), cx);
                    }),
                )
                .size_full()
                .flex()
                .flex_col()
                .justify_center()
                .items_center()
                .gap(px(6.0))
                .bg(rgba(0x0d111766))
                .text_color(rgba(0xffffffff))
                .child(format!("screepy spike 2 on {:?}", self.display))
                .child(
                    "esc quit    enter log    t click-through    l screen saver level    f fill screen    click log",
                )
                .child(div().font_family("Helvetica").child("Helvetica: ş ğ ı İ ö ü ç"))
                .child(div().w(px(240.0)).h(px(60.0)).bg(rgba(0xff0000ff)))
                .children(self.lines.clone())
        }
    }

    pub fn run() {
        application().run(|cx: &mut App| {
            println!(
                "frontmost app before opening: {}",
                window::frontmost_app().unwrap_or_else(|| "?".into())
            );
            let primary = cx.primary_display().map(|d| d.id());
            for screen in cx.displays() {
                let id = screen.id();
                let bounds = screen.bounds();
                let home = Some(id) == primary;
                println!("{id:?}: bounds {bounds:?} home {home}");
                cx.open_window(overlay_options(id, bounds, home), move |win, cx| {
                    let view = cx.new(|cx| Probe {
                        display: id,
                        focus: cx.focus_handle(),
                        lines: Vec::new(),
                    });
                    if home {
                        let focus = view.read(cx).focus.clone();
                        win.focus(&focus, cx);
                    }
                    println!("{id:?}: opened, {}", describe(win));
                    view
                })
                .detach_and_log_err(cx);
            }
        });
    }
}
