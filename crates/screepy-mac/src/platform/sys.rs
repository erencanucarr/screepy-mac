use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Result, anyhow};
use image::RgbaImage;
use objc2::MainThreadMarker;
use objc2::rc::autoreleasepool;
use objc2_app_kit::{
    NSApplication, NSCursor, NSEvent, NSEventModifierFlags, NSEventType, NSScreen,
    NSWindowAnimationBehavior,
};
use objc2_foundation::{NSLocale, NSPoint, NSRect, NSSize};
use raw_window_handle::HasWindowHandle;
use screepy_core::capture::desk::WindowInfo;
use screepy_core::clipboard::{Clip, Snapshot};
use screepy_core::geom::{Point, Rect};
use screepy_core::keys::Shortcut;
use screepy_core::ocr::vision::Seen;
use screepy_core::service::State as LoginItem;
use screepy_core::window::Toplevel;

use super::host::{Display, Frame, Host, MenuEntry, MicAccess, RecordSpec, Recorded};
use super::hotkey::HotKey;
use super::{
    capture, clipboard, coords, displays, drag, hotkey, icons, keycodes, login, mic, notify,
    permissions, spaces, status_item, stream, system, vision, window,
};

pub struct Mac;

unsafe extern "C" {
    fn malloc_zone_pressure_relief(zone: *mut std::ffi::c_void, goal: usize) -> usize;
}

static CURSOR_HIDDEN: AtomicBool = AtomicBool::new(false);

thread_local! {
    static HOT_KEYS: RefCell<HashMap<u32, HotKey>> = RefCell::new(HashMap::new());
}

fn user_temp_dir() -> Option<PathBuf> {
    let mut buf = vec![0u8; 1024];
    let len = unsafe {
        libc::confstr(
            libc::_CS_DARWIN_USER_TEMP_DIR,
            buf.as_mut_ptr().cast(),
            buf.len(),
        )
    };
    if len == 0 || len > buf.len() {
        return None;
    }
    buf.truncate(len - 1);
    let dir = PathBuf::from(String::from_utf8(buf).ok()?);
    dir.is_absolute().then_some(dir)
}

fn primary_height() -> Option<f64> {
    let mtm = MainThreadMarker::new()?;
    let screens = NSScreen::screens(mtm);
    Some(screens.firstObject()?.frame().size.height)
}

fn native(number: isize) -> Option<objc2::rc::Retained<objc2_app_kit::NSWindow>> {
    let mtm = MainThreadMarker::new()?;
    NSApplication::sharedApplication(mtm).windowWithWindowNumber(number)
}

impl Host for Mac {
    fn temp_root() -> Option<PathBuf> {
        user_temp_dir()
    }

    fn languages() -> Vec<String> {
        NSLocale::preferredLanguages()
            .iter()
            .map(|l| l.to_string())
            .collect()
    }

    fn screen_access() -> bool {
        permissions::screen_capture_allowed()
    }

    fn request_screen_access() -> bool {
        permissions::request_screen_capture()
    }

    fn displays() -> Result<Vec<Display>> {
        displays::all()
    }

    fn pointer() -> Option<Point> {
        displays::pointer()
    }

    fn windows() -> Vec<WindowInfo> {
        displays::windows()
    }

    fn prepare_capture() {
        capture::prepare();
    }

    fn capture() -> Result<Vec<Frame>> {
        autoreleasepool(|_| capture::grab_frames())
    }

    fn window_number<H: HasWindowHandle>(handle: &H) -> Option<isize> {
        let mtm = MainThreadMarker::new()?;
        window::native(handle, mtm).ok().map(|w| window::number(&w))
    }

    fn conceal(number: isize) {
        if let Some(found) = native(number) {
            found.setAlphaValue(0.0);
        }
    }

    fn fit_overlay(number: isize) -> bool {
        let Some(found) = native(number) else {
            return false;
        };
        found.setAnimationBehavior(NSWindowAnimationBehavior::None);
        let fitted = window::fill_screen(&found).is_some();
        found.setAlphaValue(1.0);
        fitted
    }

    fn retire(number: isize) {
        if let Some(found) = native(number) {
            found.setIgnoresMouseEvents(true);
            found.setAlphaValue(0.0);
        }
    }

    fn end_turn() {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let event = NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
            NSEventType::ApplicationDefined,
            NSPoint::new(0.0, 0.0),
            NSEventModifierFlags::empty(),
            0.0,
            0,
            None,
            0,
            0,
            0,
        );
        if let Some(event) = event {
            NSApplication::sharedApplication(mtm).postEvent_atStart(&event, false);
        }
    }

    fn relieve_memory() {
        unsafe {
            malloc_zone_pressure_relief(std::ptr::null_mut(), 0);
        }
    }

    fn hide_cursor() {
        if !CURSOR_HIDDEN.swap(true, Ordering::SeqCst) {
            NSCursor::hide();
        }
    }

    fn show_cursor() {
        if CURSOR_HIDDEN.swap(false, Ordering::SeqCst) {
            NSCursor::unhide();
        }
    }

    fn frontmost() -> Option<i32> {
        window::frontmost_pid()
    }

    fn active() -> bool {
        MainThreadMarker::new().is_some_and(window::app_active)
    }

    fn refresh_cursor(number: isize) {
        if let Some(found) = native(number)
            && let Some(view) = found.contentView()
        {
            found.invalidateCursorRectsForView(&view);
        }
    }

    fn hand_focus(pid: i32) -> bool {
        MainThreadMarker::new().is_some_and(|mtm| window::give_focus_to(pid, mtm))
    }

    fn resign_focus() {
        if let Some(mtm) = MainThreadMarker::new() {
            window::resign(mtm);
        }
    }

    fn install_hotkeys(on_press: fn(u32)) -> Result<()> {
        hotkey::install(on_press)
    }

    fn set_hotkey(id: u32, shortcut: Option<&Shortcut>) -> Result<()> {
        HOT_KEYS.with_borrow_mut(|keys| {
            keys.remove(&id);
            let Some(shortcut) = shortcut else {
                return Ok(());
            };
            let (code, modifiers) = keycodes::carbon(shortcut)
                .ok_or_else(|| anyhow!("{} has no key code", shortcut.key))?;
            keys.insert(id, HotKey::register(id, code, modifiers)?);
            Ok(())
        })
    }

    fn status_item(entries: &[MenuEntry], tip: &str, on_pick: fn(u32)) -> Result<()> {
        status_item::show(entries, tip, on_pick)
    }

    fn watch_spaces(on_change: fn()) -> Result<()> {
        spaces::watch(on_change)
    }

    fn request_notifications() {
        notify::request_authorization();
    }

    fn notification_state() -> String {
        notify::state()
    }

    fn screenshot_shortcuts() -> Vec<(u32, screepy_core::takeover::Entry)> {
        super::shortcuts::screenshot_shortcuts()
    }

    fn login_item() -> LoginItem {
        login::state()
    }

    fn set_login_item(on: bool) -> Result<()> {
        login::set(on)
    }

    fn os_version() -> String {
        system::os_version()
    }

    fn hardware() -> String {
        system::hardware()
    }

    fn reveal(number: isize) {
        if let Some(found) = native(number) {
            found.setAlphaValue(1.0);
        }
    }

    fn drag_file(number: isize, file: &Path, on_end: fn(bool)) -> Result<()> {
        drag::begin(number, file, on_end)
    }

    fn popup_menu(entries: &[MenuEntry]) -> Result<()> {
        status_item::popup(entries)
    }

    fn frame(number: isize) -> Option<Rect> {
        let found = native(number)?;
        let f = found.frame();
        let cocoa = Rect::new(f.origin.x, f.origin.y, f.size.width, f.size.height);
        Some(coords::flip_rect(primary_height()?, cocoa))
    }

    fn set_frame(number: isize, frame: &Rect) {
        if let (Some(found), Some(height)) = (native(number), primary_height()) {
            let r = coords::flip_rect(height, *frame);
            let to = NSRect::new(NSPoint::new(r.x, r.y), NSSize::new(r.w, r.h));
            found.setFrame_display(to, true);
        }
    }

    fn set_alpha(number: isize, alpha: f64) {
        if let Some(found) = native(number) {
            found.setAlphaValue(alpha);
        }
    }

    fn set_click_through(number: isize, on: bool) {
        if let Some(found) = native(number) {
            found.setIgnoresMouseEvents(on);
        }
    }

    fn float(number: isize) {
        if let Some(found) = native(number) {
            found.setLevel(window::LEVEL_FLOATING);
            found.setAnimationBehavior(NSWindowAnimationBehavior::None);
        }
    }

    fn sink(number: isize) {
        if let Some(found) = native(number) {
            found.setLevel(window::LEVEL_NORMAL);
        }
    }

    fn make_plain(number: isize) {
        if let Some(found) = native(number) {
            window::make_plain(&found);
        }
    }

    fn frost(number: isize, radius: f64) -> bool {
        native(number).is_some_and(|found| {
            found.setAnimationBehavior(NSWindowAnimationBehavior::None);
            window::frost(&found, radius)
        })
    }

    fn claim_clicks(number: isize) {
        if let Some(found) = native(number) {
            window::claim_clicks(&found);
        }
    }

    fn app_of(pid: i32) -> Option<(String, String)> {
        window::app_of(pid)
    }

    fn app_name(bundle: &str) -> Option<String> {
        window::app_name(bundle)
    }

    fn app_icon(bundle: &str, pixels: u32) -> Option<RgbaImage> {
        icons::of_bundle(bundle, pixels)
    }

    fn ocr_languages() -> Result<Vec<String>> {
        vision::supported_languages(vision::Level::Accurate)
    }

    fn ocr(image: &Path, languages: &[String]) -> Result<Vec<Seen>> {
        vision::recognise(image, languages)
    }

    fn qr_codes(image: &Path) -> Result<Vec<String>> {
        vision::qr_codes(image)
    }

    fn toplevels() -> Result<Vec<Toplevel>> {
        capture::toplevels()
    }

    fn capture_window(id: &str) -> Result<RgbaImage> {
        autoreleasepool(|_| capture::grab_window(id))
    }

    fn clip_count() -> i64 {
        clipboard::count()
    }

    fn clip_read() -> Snapshot {
        autoreleasepool(|_| clipboard::read())
    }

    fn clip_write(clip: &Clip) -> Result<i64> {
        autoreleasepool(|_| clipboard::write(clip))
    }

    fn clip_put(snapshot: &Snapshot) -> Result<i64> {
        autoreleasepool(|_| clipboard::put(snapshot))
    }

    fn clip_clear() -> i64 {
        clipboard::clear()
    }

    fn mic_access() -> MicAccess {
        mic::access()
    }

    fn request_mic_access() -> bool {
        mic::request()
    }

    fn record_start(spec: &RecordSpec, on_end: fn()) -> Result<()> {
        autoreleasepool(|_| stream::start(spec, on_end))
    }

    fn record_mic(on: bool) {
        stream::set_mic(on);
    }

    fn record_stop() -> Result<Recorded> {
        autoreleasepool(|_| stream::stop())
    }

    fn region_open(display: u32, source: &Rect, size: (u32, u32), hide: &[isize]) -> Result<()> {
        stream::open_region(display, source, size, hide)
    }

    fn region_grab() -> Result<RgbaImage> {
        autoreleasepool(|_| stream::grab_region())
    }

    fn region_close() {
        stream::close_region();
    }
}
