use anyhow::{Context, Result, bail};
use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::Bool;
use objc2_app_kit::{
    NSApplication, NSApplicationActivationOptions, NSBezierPath, NSColor, NSImage,
    NSRunningApplication, NSView, NSVisualEffectState, NSVisualEffectView, NSWindow,
    NSWindowStyleMask, NSWorkspace,
};
use objc2_foundation::{NSEdgeInsets, NSPoint, NSRect, NSSize, NSString};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use screepy_core::geom::Rect;

use super::coords;

pub const LEVEL_NORMAL: isize = 0;
pub const LEVEL_FLOATING: isize = 3;
pub const LEVEL_POP_UP: isize = 101;
pub const LEVEL_SCREEN_SAVER: isize = 1000;

pub fn native(handle: &impl HasWindowHandle, _mtm: MainThreadMarker) -> Result<Retained<NSWindow>> {
    let handle = handle
        .window_handle()
        .map_err(|e| anyhow::anyhow!("no window handle: {e}"))?;
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
        bail!("not an AppKit window");
    };
    let view: &NSView = unsafe { appkit.ns_view.cast::<NSView>().as_ref() };
    view.window().context("the view is not in a window")
}

pub fn number(window: &NSWindow) -> isize {
    window.windowNumber()
}

pub fn set_click_through(window: &NSWindow, on: bool) {
    window.setIgnoresMouseEvents(on);
}

pub fn click_through(window: &NSWindow) -> bool {
    window.ignoresMouseEvents()
}

pub fn level(window: &NSWindow) -> isize {
    window.level()
}

pub fn set_level(window: &NSWindow, level: isize) {
    window.setLevel(level);
}

pub fn frame(window: &NSWindow) -> NSRect {
    window.frame()
}

pub fn fill_screen(window: &NSWindow) -> Option<NSRect> {
    let screen = window.screen()?.frame();
    let mut style = window.styleMask();
    style.remove(NSWindowStyleMask::Titled);
    window.setStyleMask(style);
    window.setFrame_display(screen, true);
    Some(window.frame())
}

/// Drops the title bar style and the window shadow. A transparent GPUI pop-up keeps the
/// Titled bit, and AppKit draws its rounded frame and shadow around the whole window, not
/// only around what GPUI paints.
pub fn make_plain(window: &NSWindow) {
    let frame = window.frame();
    let mut style = window.styleMask();
    style.remove(NSWindowStyleMask::Titled);
    window.setStyleMask(style);
    window.setHasShadow(false);
    window.setFrame_display(frame, true);
}

fn corner_mask(radius: f64) -> Retained<NSImage> {
    let side = radius * 2.0 + 1.0;
    let draw = RcBlock::new(move |rect: NSRect| -> Bool {
        NSColor::blackColor().set();
        NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(rect, radius, radius).fill();
        Bool::YES
    });
    let image =
        NSImage::imageWithSize_flipped_drawingHandler(NSSize::new(side, side), false, &draw);
    image.setCapInsets(NSEdgeInsets {
        top: radius,
        left: radius,
        bottom: radius,
        right: radius,
    });
    image
}

fn plain(r: NSRect) -> Rect {
    Rect::new(r.origin.x, r.origin.y, r.size.width, r.size.height)
}

fn short(view: &NSView, name: &str, of: NSRect) -> bool {
    let frame = view.frame();
    if coords::fills(&plain(of), &plain(frame)) {
        return false;
    }
    screepy_core::log_warn!(
        "window: the {name} view is at {:?}, not {:?}",
        plain(frame),
        plain(of)
    );
    true
}

pub fn fill(window: &NSWindow) {
    let Some(content) = window.contentView() else {
        return;
    };
    let frame = window.frame();
    let inner = window.contentRectForFrameRect(frame);
    let origin = NSPoint::new(
        inner.origin.x - frame.origin.x,
        inner.origin.y - frame.origin.y,
    );
    short(&content, "content", NSRect::new(origin, inner.size));
    let bounds = content.bounds();
    for view in content.subviews().iter() {
        if short(&view, "inner", bounds) {
            view.setFrame(bounds);
        }
    }
}

pub fn claim_clicks(window: &NSWindow) {
    window.setIgnoresMouseEvents(true);
    window.setIgnoresMouseEvents(false);
}

pub fn frost(window: &NSWindow, radius: f64) -> bool {
    let frame = window.frame();
    let mut style = window.styleMask();
    style.remove(NSWindowStyleMask::Titled);
    window.setStyleMask(style);
    window.setFrame_display(frame, true);
    fill(window);
    let mut frosted = false;
    if let Some(content) = window.contentView() {
        for view in content.subviews().iter() {
            if let Ok(effect) = view.downcast::<NSVisualEffectView>() {
                effect.setState(NSVisualEffectState::Active);
                effect.setMaskImage(Some(&corner_mask(radius)));
                frosted = true;
            }
        }
    }
    window.setHasShadow(true);
    window.invalidateShadow();
    frosted
}

pub fn app_of(pid: i32) -> Option<(String, String)> {
    let app = NSRunningApplication::runningApplicationWithProcessIdentifier(pid)?;
    let bundle = app.bundleIdentifier()?.to_string();
    let name = app.localizedName().map(|n| n.to_string());
    Some((bundle, name.unwrap_or_default()))
}

pub fn app_name(bundle: &str) -> Option<String> {
    let running =
        NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(bundle));
    let name = running.firstObject()?.localizedName()?;
    Some(name.to_string())
}

pub fn is_key(window: &NSWindow) -> bool {
    window.isKeyWindow()
}

pub fn frontmost_app() -> Option<String> {
    let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
    app.localizedName().map(|n| n.to_string())
}

// ---- activation

pub fn frontmost_pid() -> Option<i32> {
    let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
    Some(app.processIdentifier())
}

pub fn app_active(mtm: MainThreadMarker) -> bool {
    NSApplication::sharedApplication(mtm).isActive()
}

/// Hands keyboard focus to another application: yields the activation to it, then asks
/// it to come forward. False when it is gone or refuses.
pub fn give_focus_to(pid: i32, mtm: MainThreadMarker) -> bool {
    let Some(target) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid) else {
        return false;
    };
    if target.isTerminated() {
        return false;
    }
    NSApplication::sharedApplication(mtm).yieldActivationToApplication(&target);
    target.activateWithOptions(NSApplicationActivationOptions::empty())
}

pub fn resign(mtm: MainThreadMarker) {
    NSApplication::sharedApplication(mtm).deactivate();
}
