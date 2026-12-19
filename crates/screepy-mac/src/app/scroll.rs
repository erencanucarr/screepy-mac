use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;

use anyhow::anyhow;
use gpui::{App, AppContext, AsyncApp};
use image::RgbImage;
use screepy_core::clipboard::Clip;
use screepy_core::geom::Rect;
use screepy_core::scroll::ScrollRequest;
use screepy_core::scroll::work::{self, CANCEL, DONE, Finish, Panel, RUN, Update};
use screepy_core::shot::{Area, Kind, ResultKind, ShotResult};
use screepy_core::{deliver, files, record};

use super::windows::{self, Slot, Stage};
use super::{Daemon, Event, post};
use crate::platform::host::{Host, Sys};
use crate::ui::record::{MARGIN, options};
use crate::ui::scroll::{self as view, Act, ControlView, OutlineView};

const SETTLE: Duration = Duration::from_millis(300);

pub enum ScrollEvent {
    Update(Update),
    Done(Option<RgbImage>),
}

pub(super) struct Scroll {
    ticket: u64,
    output: String,
    area: Rect,
    panel: Panel,
    ctl: Arc<AtomicU8>,
    control: Option<Slot<ControlView>>,
    outline: Option<Slot<OutlineView>>,
}

impl Scroll {
    fn close(&self, cx: &mut App) {
        self.ctl.store(CANCEL, Ordering::Relaxed);
        if let Some(slot) = &self.control {
            slot.close(cx);
        }
        if let Some(slot) = &self.outline {
            slot.close(cx);
        }
    }

    fn numbers(&self) -> Vec<isize> {
        let control = self.control.as_ref().and_then(|s| s.number);
        let outline = self.outline.as_ref().and_then(|s| s.number);
        control.into_iter().chain(outline).collect()
    }
}

impl Daemon {
    pub(super) fn scrolling(&self) -> bool {
        self.scroll.borrow().is_some()
    }

    fn with_scroll<R>(&self, ticket: u64, act: impl FnOnce(&mut Scroll) -> R) -> Option<R> {
        let mut slot = self.scroll.borrow_mut();
        slot.as_mut().filter(|s| s.ticket == ticket).map(act)
    }

    fn sync_scroll(&self, cx: &mut App) {
        let found = self.scroll.borrow().as_ref().map(|s| {
            (
                s.panel,
                s.control.as_ref().map(|c| c.handle),
                s.outline.as_ref().map(|o| o.handle),
            )
        });
        let Some((panel, control, outline)) = found else {
            return;
        };
        if let Some(handle) = control {
            let _ = handle.update(cx, |v, _, cx| v.set(panel, cx));
        }
        if let Some(handle) = outline {
            let _ = handle.update(cx, |v, _, cx| v.set_lost(panel.lost(), cx));
        }
    }

    fn end_scroll(&self, cx: &mut App) -> Option<Scroll> {
        let scroll = self.scroll.take()?;
        scroll.close(cx);
        self.refresh_menu();
        Some(scroll)
    }

    fn fail_scroll(&self, error: &anyhow::Error, cx: &mut App) {
        self.end_scroll(cx);
        self.fail(self.t.scroll_failed, error, cx);
    }

    pub(super) fn scroll(self: &Rc<Self>, req: ScrollRequest, cx: &mut App) {
        if self.recording() || self.scrolling() {
            return;
        }
        let ticket = self.scroll_gen.get() + 1;
        self.scroll_gen.set(ticket);
        let ctl = Arc::new(AtomicU8::new(RUN));
        self.scroll.replace(Some(Scroll {
            ticket,
            output: req.output.name.clone(),
            area: req.area,
            panel: Panel::default(),
            ctl: ctl.clone(),
            control: None,
            outline: None,
        }));
        self.refresh_menu();
        let this = self.clone();
        cx.spawn(async move |cx| {
            if let Err(e) = this.run_scroll(ticket, req, ctl, cx).await {
                cx.update(|cx| {
                    if this.with_scroll(ticket, |_| ()).is_some() {
                        this.fail_scroll(&e, cx);
                    }
                });
            }
        })
        .detach();
    }

    async fn run_scroll(
        self: &Rc<Self>,
        ticket: u64,
        req: ScrollRequest,
        ctl: Arc<AtomicU8>,
        cx: &mut AsyncApp,
    ) -> anyhow::Result<()> {
        let stage = Stage::find(&req.output.name, cx)
            .ok_or_else(|| anyhow!("display {} has no window target", req.output.name))?;
        let (display, bounds) = stage.home();
        let screen = (req.output.width, req.output.height);
        let theme = cx.update(|cx| self.refresh_theme(cx));
        let t = self.t;
        let (interval, max_height) = {
            let config = self.config.borrow();
            (
                work::interval(config.scroll.interval),
                config.scroll.max_height,
            )
        };

        let for_view = theme.clone();
        let area = req.area;
        let outline = windows::cover(display, bounds, cx, move |cx| {
            cx.new(|_| OutlineView::new(area, for_view))
        })
        .await?;
        let mut outline = Some(outline);
        self.with_scroll(ticket, |s| s.outline = outline.take());
        if let Some(stale) = outline {
            cx.update(|cx| stale.close(cx));
            return Ok(());
        }

        let room = view::window_size(&theme, t, max_height);
        let bar = (room.0 - 2.0 * MARGIN, room.1 - 2.0 * MARGIN);
        let (display, origin) = stage.seat(screen, &req.area, bar);
        let weak = Rc::downgrade(self);
        let on_act: view::OnAct = Rc::new(move |act, cx| {
            if let Some(this) = weak.upgrade() {
                match act {
                    Act::Finish => this.finish_scroll(cx),
                    Act::Cancel => this.cancel_scroll(cx),
                }
            }
        });
        let control = windows::bar(options(display, origin, room), cx, move |window, cx| {
            cx.new(|cx| ControlView::new(theme, t, on_act, window, cx))
        })
        .await?;
        let mut control = Some(control);
        let hide = self.with_scroll(ticket, |s| {
            s.control = control.take();
            s.numbers()
        });
        let Some(hide) = hide else {
            if let Some(stale) = control {
                cx.update(|cx| stale.close(cx));
            }
            return Ok(());
        };

        let display_number: u32 = req
            .output
            .name
            .parse()
            .map_err(|_| anyhow!("display {} has no number", req.output.name))?;
        let source = record::source_of(&req.crop, req.k);
        let size = (req.crop.w, req.crop.h);
        cx.background_executor()
            .spawn(async move { Sys::region_open(display_number, &source, size, &hide) })
            .await?;
        cx.background_executor().timer(SETTLE).await;
        if self.with_scroll(ticket, |s| s.panel.begin()).is_none() {
            Sys::region_close();
            return Ok(());
        }
        cx.update(|cx| self.sync_scroll(cx));
        std::thread::Builder::new()
            .name("screepy-scroll".into())
            .spawn(move || {
                let sheet = work::work(Sys::region_grab, interval, max_height, &ctl, |update| {
                    post(Event::Scroll(ticket, ScrollEvent::Update(update)));
                });
                Sys::region_close();
                post(Event::Scroll(ticket, ScrollEvent::Done(sheet)));
            })
            .map_err(|e| anyhow!("cannot start the scrolling thread: {e}"))?;
        Ok(())
    }

    /// Enter, the check button, `screepy stop`: stitch what was captured.
    pub(super) fn finish_scroll(&self, cx: &mut App) {
        let finish = self.scroll.borrow_mut().as_mut().map(|s| {
            let finish = s.panel.finish();
            if finish == Finish::Done {
                s.ctl.store(DONE, Ordering::Relaxed);
            }
            finish
        });
        match finish {
            Some(Finish::Cancel) => {
                self.end_scroll(cx);
            }
            Some(Finish::Done) => self.sync_scroll(cx),
            Some(Finish::Nothing) | None => {}
        }
    }

    pub(super) fn cancel_scroll(&self, cx: &mut App) {
        let open = self
            .scroll
            .borrow()
            .as_ref()
            .is_some_and(|s| s.panel.can_cancel());
        if open {
            self.end_scroll(cx);
        }
    }

    pub(super) fn shutdown_scroll(&self, cx: &mut App) {
        self.end_scroll(cx);
    }

    pub(super) fn scroll_event(self: &Rc<Self>, ticket: u64, event: ScrollEvent, cx: &mut App) {
        let t = self.t;
        match event {
            ScrollEvent::Update(Update::Failed) => {
                if self.with_scroll(ticket, |_| ()).is_some() {
                    self.fail_scroll(&anyhow!("the area could not be captured"), cx);
                }
            }
            ScrollEvent::Update(update) => {
                let control = self.with_scroll(ticket, |s| {
                    s.panel.on(&update);
                    s.control.as_ref().map(|c| c.handle)
                });
                let Some(control) = control else {
                    return;
                };
                if let (
                    Some(handle),
                    Update::Frame {
                        preview: Some(preview),
                        ..
                    },
                ) = (control, update)
                {
                    let _ = handle.update(cx, |v, _, cx| v.set_preview(preview, cx));
                }
                self.sync_scroll(cx);
            }
            ScrollEvent::Done(None) => {
                // Cancelled runs are gone already; a failed one reported itself.
            }
            ScrollEvent::Done(Some(sheet)) => {
                if self.with_scroll(ticket, |_| ()).is_none() {
                    return;
                }
                let config = self.config.borrow().clone();
                let this = self.clone();
                cx.spawn(async move |cx| {
                    let stored = cx
                        .background_executor()
                        .spawn(async move { deliver::store_scroll(&sheet, &config, t) })
                        .await;
                    cx.update(|cx| {
                        if this.with_scroll(ticket, |_| ()).is_none() {
                            if let Ok(stored) = stored {
                                let _ = std::fs::remove_file(stored.path);
                            }
                            return;
                        }
                        let Some(scroll) = this.end_scroll(cx) else {
                            return;
                        };
                        match stored {
                            Ok(stored) => {
                                if let Err(e) = this.copy(&Clip::Png(stored.png), true) {
                                    this.fail(t.failed, &e, cx);
                                }
                                screepy_core::log_info!("saved {}", stored.path.display());
                                let mut result = ShotResult::new(ResultKind::Photo);
                                result.image = Some(stored.path.clone());
                                result.file = Some(stored.path);
                                result.what =
                                    format!("{} · {}", t.kind(Kind::Scroll), files::clock());
                                result.dims = stored.dims;
                                result.area = Some(Area {
                                    output: scroll.output,
                                    rect: scroll.area,
                                });
                                this.remember(&result, true, 0, cx);
                                this.show_card(result, cx);
                            }
                            Err(e) => this.fail(t.scroll_failed, &e, cx),
                        }
                    });
                })
                .detach();
            }
        }
    }
}
