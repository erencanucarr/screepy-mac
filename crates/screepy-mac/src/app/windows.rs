use std::time::Duration;

use anyhow::Result;
use gpui::{
    App, AsyncApp, Bounds, DisplayId, Entity, Pixels, Render, Window, WindowHandle, WindowOptions,
};
use screepy_core::geom::Rect;
use screepy_core::record::{self, Seat};

use crate::platform::host::{Host, Sys};
use crate::ui::panel;
use crate::ui::record::{MARGIN, origin};

/// GPUI closes a removed window a moment later, on the main queue.
const RELEASE_AFTER: Duration = Duration::from_millis(400);

/// Call after removing a window. AppKit only autoreleases a closed window; its
/// textures and drawables (megabytes for a card, tens of them for a full-screen
/// overlay) stay until the event loop finishes a turn, which a daemon driven by
/// commands may not do for a long time.
pub(super) fn release_later(cx: &mut App) {
    cx.spawn(async move |cx| {
        cx.background_executor().timer(RELEASE_AFTER).await;
        Sys::end_turn();
        cx.background_executor().timer(RELEASE_AFTER).await;
        Sys::relieve_memory();
    })
    .detach();
}

/// A window of the daemon and its native number.
pub(super) struct Slot<V> {
    pub(super) handle: WindowHandle<V>,
    pub(super) number: Option<isize>,
}

impl<V: Render + 'static> Slot<V> {
    pub(super) fn close(&self, cx: &mut App) {
        if let Some(number) = self.number {
            Sys::retire(number);
        }
        let _ = self
            .handle
            .update(cx, |_, window, _| window.remove_window());
        release_later(cx);
    }
}

fn number_of<V: Render + 'static>(handle: WindowHandle<V>, cx: &mut AsyncApp) -> Option<isize> {
    cx.update(|cx| {
        handle
            .update(cx, |_, window, _| Sys::window_number(&*window))
            .ok()
            .flatten()
    })
}

/// A click-through window over a whole display.
pub(super) async fn cover<V: Render + 'static>(
    display: DisplayId,
    bounds: Bounds<Pixels>,
    cx: &mut AsyncApp,
    build: impl FnOnce(&mut App) -> Entity<V> + 'static,
) -> Result<Slot<V>> {
    let handle = cx
        .open_window(
            panel::overlay_options(display, bounds, false),
            move |window, cx| {
                if let Some(number) = Sys::window_number(&*window) {
                    Sys::conceal(number);
                }
                build(cx)
            },
        )
        .await?;
    let number = number_of(handle, cx);
    // Outside the App borrow: these resize and restyle the window.
    if let Some(number) = number {
        Sys::fit_overlay(number);
        Sys::set_click_through(number, true);
    }
    Ok(Slot { handle, number })
}

/// A small floating window without a frame.
pub(super) async fn bar<V: Render + 'static>(
    options: WindowOptions,
    cx: &mut AsyncApp,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
) -> Result<Slot<V>> {
    let handle = cx.open_window(options, build).await?;
    let number = number_of(handle, cx);
    if let Some(number) = number {
        Sys::make_plain(number);
    }
    Ok(Slot { handle, number })
}

/// The displays as GPUI knows them, and the one a capture runs on.
pub(super) struct Stage {
    displays: Vec<(DisplayId, Bounds<Pixels>, Bounds<Pixels>)>,
    home: usize,
}

fn span(b: &Bounds<Pixels>) -> (f64, f64) {
    (
        f64::from(f32::from(b.size.width)),
        f64::from(f32::from(b.size.height)),
    )
}

impl Stage {
    pub(super) fn find(output: &str, cx: &mut AsyncApp) -> Option<Stage> {
        let displays = cx.update(|cx| {
            cx.displays()
                .iter()
                .map(|d| (d.id(), d.bounds(), d.visible_bounds()))
                .collect::<Vec<_>>()
        });
        let home = displays
            .iter()
            .position(|(id, _, _)| u64::from(*id).to_string() == output)?;
        Some(Stage { displays, home })
    }

    pub(super) fn home(&self) -> (DisplayId, Bounds<Pixels>) {
        let (display, bounds, _) = self.displays[self.home];
        (display, bounds)
    }

    /// Where a bar of this size goes for a capture of `shown`: the display and the
    /// origin of its window, which is larger than the bar by the shadow margin.
    pub(super) fn seat(
        &self,
        screen: (f64, f64),
        shown: &Rect,
        bar: (f64, f64),
    ) -> (DisplayId, gpui::Point<Pixels>) {
        let (display, bounds, visible) = self.displays[self.home];
        let others: Vec<usize> = (0..self.displays.len())
            .filter(|i| *i != self.home)
            .collect();
        let sizes: Vec<(f64, f64)> = others.iter().map(|i| span(&self.displays[*i].1)).collect();
        let top = f64::from(f32::from(visible.origin.y - bounds.origin.y)).max(0.0);
        let (display, bounds, at) = match record::seat(screen, shown, bar, &sizes, top) {
            Seat::Here(at) => (display, bounds, at),
            Seat::Other { index, at } => {
                let (display, bounds, _) = self.displays[others[index]];
                (display, bounds, at)
            }
        };
        (display, origin(bounds, at.x - MARGIN, at.y - MARGIN))
    }
}
