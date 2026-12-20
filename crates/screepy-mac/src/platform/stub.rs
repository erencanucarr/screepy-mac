use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use image::RgbaImage;
use raw_window_handle::HasWindowHandle;
use screepy_core::capture::desk::WindowInfo;
use screepy_core::clipboard::{Clip, Snapshot};
use screepy_core::geom::{Point, Rect};
use screepy_core::keys::Shortcut;
use screepy_core::ocr::vision::Seen;
use screepy_core::service::State as LoginItem;
use screepy_core::window::Toplevel;

use super::host::{Display, Frame, Host, MenuEntry, MicAccess, RecordSpec, Recorded};

pub struct Stub;

thread_local! {
    static BOARD: std::cell::RefCell<(i64, Snapshot)> = const { std::cell::RefCell::new((0, Snapshot { items: Vec::new() })) };
}

const ONLY_MAC: &str = "screepy runs on macOS only";

impl Host for Stub {
    fn temp_root() -> Option<PathBuf> {
        None
    }

    fn languages() -> Vec<String> {
        Vec::new()
    }

    fn screen_access() -> bool {
        false
    }

    fn request_screen_access() -> bool {
        false
    }

    fn displays() -> Result<Vec<Display>> {
        bail!(ONLY_MAC)
    }

    fn pointer() -> Option<Point> {
        None
    }

    fn windows() -> Vec<WindowInfo> {
        Vec::new()
    }

    fn prepare_capture() {}

    fn capture() -> Result<Vec<Frame>> {
        bail!(ONLY_MAC)
    }

    fn window_number<H: HasWindowHandle>(_handle: &H) -> Option<isize> {
        None
    }

    fn conceal(_number: isize) {}

    fn fit_overlay(_number: isize) -> bool {
        false
    }

    fn retire(_number: isize) {}

    fn end_turn() {}

    fn relieve_memory() {}

    fn hide_cursor() {}

    fn show_cursor() {}

    fn frontmost() -> Option<i32> {
        None
    }

    fn active() -> bool {
        false
    }

    fn refresh_cursor(_number: isize) {}

    fn hand_focus(_pid: i32) -> bool {
        false
    }

    fn resign_focus() {}

    fn install_hotkeys(_on_press: fn(u32)) -> Result<()> {
        Ok(())
    }

    fn set_hotkey(_id: u32, _shortcut: Option<&Shortcut>) -> Result<()> {
        Ok(())
    }

    fn status_item(_entries: &[MenuEntry], _tip: &str, _on_pick: fn(u32)) -> Result<()> {
        Ok(())
    }

    fn watch_spaces(_on_change: fn()) -> Result<()> {
        Ok(())
    }

    fn request_notifications() {}

    fn notification_state() -> String {
        ONLY_MAC.to_owned()
    }

    fn screenshot_shortcuts() -> Vec<(u32, screepy_core::takeover::Entry)> {
        Vec::new()
    }

    fn login_item() -> LoginItem {
        LoginItem::Unknown
    }

    fn set_login_item(_on: bool) -> Result<()> {
        bail!(ONLY_MAC)
    }

    fn os_version() -> String {
        ONLY_MAC.to_owned()
    }

    fn hardware() -> String {
        std::env::consts::ARCH.to_owned()
    }

    fn reveal(_number: isize) {}

    fn drag_file(_number: isize, _file: &Path, _on_end: fn(bool)) -> Result<()> {
        Ok(())
    }

    fn popup_menu(_entries: &[MenuEntry]) -> Result<()> {
        Ok(())
    }

    fn frame(_number: isize) -> Option<Rect> {
        None
    }

    fn set_frame(_number: isize, _frame: &Rect) {}

    fn set_alpha(_number: isize, _alpha: f64) {}

    fn set_click_through(_number: isize, _on: bool) {}

    fn float(_number: isize) {}

    fn sink(_number: isize) {}

    fn make_plain(_number: isize) {}

    fn frost(_number: isize, _radius: f64) -> bool {
        false
    }

    fn claim_clicks(_number: isize) {}

    fn app_of(_pid: i32) -> Option<(String, String)> {
        None
    }

    fn app_name(_bundle: &str) -> Option<String> {
        None
    }

    fn app_icon(_bundle: &str, _pixels: u32) -> Option<RgbaImage> {
        None
    }

    fn ocr_languages() -> Result<Vec<String>> {
        Ok(Vec::new())
    }

    fn ocr(_image: &Path, _languages: &[String]) -> Result<Vec<Seen>> {
        anyhow::bail!("text recognition needs macOS")
    }

    fn qr_codes(_image: &Path) -> Result<Vec<String>> {
        anyhow::bail!("QR reading needs macOS")
    }

    fn toplevels() -> Result<Vec<Toplevel>> {
        Ok(Vec::new())
    }

    fn capture_window(_id: &str) -> Result<RgbaImage> {
        anyhow::bail!("window capture needs macOS")
    }

    fn clip_count() -> i64 {
        BOARD.with_borrow(|b| b.0)
    }

    fn clip_read() -> Snapshot {
        BOARD.with_borrow(|b| b.1.clone())
    }

    fn clip_write(clip: &Clip) -> Result<i64> {
        let entry = match clip {
            Clip::Png(bytes) => ("public.png".to_owned(), bytes.clone()),
            Clip::Text { text, .. } => (
                "public.utf8-plain-text".to_owned(),
                text.clone().into_bytes(),
            ),
            Clip::File(path) => (
                "public.file-url".to_owned(),
                path.to_string_lossy().into_owned().into_bytes(),
            ),
        };
        Self::clip_put(&Snapshot {
            items: vec![vec![entry]],
        })
    }

    fn clip_put(snapshot: &Snapshot) -> Result<i64> {
        Ok(BOARD.with_borrow_mut(|b| {
            *b = (b.0 + 1, snapshot.clone());
            b.0
        }))
    }

    fn clip_clear() -> i64 {
        BOARD.with_borrow_mut(|b| {
            *b = (b.0 + 1, Snapshot::default());
            b.0
        })
    }

    fn mic_access() -> MicAccess {
        MicAccess::Denied
    }

    fn request_mic_access() -> bool {
        false
    }

    fn record_start(_spec: &RecordSpec, _on_end: fn()) -> Result<()> {
        bail!(ONLY_MAC)
    }

    fn record_mic(_on: bool) {}

    fn record_stop() -> Result<Recorded> {
        bail!(ONLY_MAC)
    }

    fn region_open(
        _display: u32,
        _source: &Rect,
        _size: (u32, u32),
        _hide: &[isize],
    ) -> Result<()> {
        bail!(ONLY_MAC)
    }

    fn region_grab() -> Result<RgbaImage> {
        bail!(ONLY_MAC)
    }

    fn region_close() {}
}
