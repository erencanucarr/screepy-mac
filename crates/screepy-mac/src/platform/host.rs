use std::path::{Path, PathBuf};

use anyhow::Result;
use image::RgbaImage;
use raw_window_handle::HasWindowHandle;
use screepy_core::capture::OutputInfo;
use screepy_core::capture::desk::WindowInfo;
use screepy_core::clipboard::{Clip, Snapshot};
use screepy_core::geom::{Point, Rect};
use screepy_core::keys::Shortcut;
use screepy_core::ocr::vision::Seen;
use screepy_core::service::State as LoginItem;
use screepy_core::window::Toplevel;

#[derive(Clone, Debug, PartialEq)]
pub struct Display {
    pub id: u32,
    pub output: OutputInfo,
    pub scale: f64,
    pub pixels: (u32, u32),
}

pub struct Frame {
    pub display: u32,
    pub output: OutputInfo,
    pub scale: f64,
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuEntry {
    pub id: u32,
    pub title: String,
    pub key: Option<Shortcut>,
    pub checked: bool,
    pub enabled: bool,
}

impl MenuEntry {
    pub const SEPARATOR: u32 = 0;

    pub fn separator() -> Self {
        Self {
            id: Self::SEPARATOR,
            title: String::new(),
            key: None,
            checked: false,
            enabled: true,
        }
    }

    pub fn new(id: u32, title: impl Into<String>, key: Option<Shortcut>) -> Self {
        Self {
            id,
            title: title.into(),
            key,
            checked: false,
            enabled: true,
        }
    }

    pub fn checked(mut self, on: bool) -> Self {
        self.checked = on;
        self
    }

    pub fn disabled(mut self) -> Self {
        self.enabled = false;
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Mp4 { bit_rate: u32 },
    Gif,
}

/// What to record: a rectangle of one display, in points relative to that display,
/// scaled to `size` pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct RecordSpec {
    pub display: u32,
    pub source: Rect,
    pub size: (u32, u32),
    pub fps: u32,
    pub system: bool,
    pub mic: bool,
    pub target: Target,
    pub path: PathBuf,
    /// Window numbers of Screepy's own windows that must stay out of the picture.
    pub hide: Vec<isize>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Recorded {
    pub frames: u64,
    pub dropped: u64,
    pub audio: u64,
    pub mic: u64,
    pub millis: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MicAccess {
    Granted,
    Undecided,
    Denied,
}

pub const PRIVACY_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture";
pub const KEYBOARD_URL: &str = "x-apple.systempreferences:com.apple.Keyboard-Settings.extension";

pub trait Host {
    fn temp_root() -> Option<PathBuf>;
    fn languages() -> Vec<String>;
    fn screen_access() -> bool;
    fn request_screen_access() -> bool;
    fn displays() -> Result<Vec<Display>>;
    fn pointer() -> Option<Point>;
    fn windows() -> Vec<WindowInfo>;
    fn prepare_capture();
    fn capture() -> Result<Vec<Frame>>;
    fn window_number<H: HasWindowHandle>(handle: &H) -> Option<isize>;
    fn conceal(number: isize);
    fn fit_overlay(number: isize) -> bool;
    fn retire(number: isize);
    /// Lets AppKit finish the current turn of its event loop. A closed window is only
    /// autoreleased, and it goes away, with the textures of what it showed, when a turn
    /// ends; that takes an event, and a daemon driven by commands gets none.
    fn end_turn();
    fn relieve_memory();
    fn hide_cursor();
    fn show_cursor();
    /// Process id of the application in front.
    fn frontmost() -> Option<i32>;
    /// True when Screepy is the active application.
    fn active() -> bool;
    /// Asks AppKit to apply the window's cursor again. Cursors set while Screepy was not yet
    /// active are dropped, and GPUI sets a cursor only when its style changes.
    fn refresh_cursor(number: isize);
    /// Gives keyboard focus to another application; false when it cannot take it.
    fn hand_focus(pid: i32) -> bool;
    /// Stops being the active application without naming a successor.
    fn resign_focus();
    fn install_hotkeys(on_press: fn(u32)) -> Result<()>;
    fn set_hotkey(id: u32, shortcut: Option<&Shortcut>) -> Result<()>;
    fn status_item(entries: &[MenuEntry], tip: &str, on_pick: fn(u32)) -> Result<()>;
    fn watch_spaces(on_change: fn()) -> Result<()>;
    fn request_notifications();
    fn notification_state() -> String;
    fn login_item() -> LoginItem;
    /// macOS's own screenshot shortcuts that its preferences name, by symbolic hot key id.
    fn screenshot_shortcuts() -> Vec<(u32, screepy_core::takeover::Entry)>;
    fn set_login_item(on: bool) -> Result<()>;
    fn os_version() -> String;
    fn hardware() -> String;
    fn reveal(number: isize);
    fn drag_file(number: isize, file: &Path, on_end: fn(bool)) -> Result<()>;
    fn popup_menu(entries: &[MenuEntry]) -> Result<()>;
    fn frame(number: isize) -> Option<Rect>;
    fn set_frame(number: isize, frame: &Rect);
    fn set_alpha(number: isize, alpha: f64);
    fn set_click_through(number: isize, on: bool);
    fn float(number: isize);
    /// Drops a floating window to the normal level, so that a panel can open above it.
    fn sink(number: isize);
    /// Removes the frame and shadow AppKit draws around a transparent pop-up window.
    fn make_plain(number: isize);
    fn frost(number: isize, radius: f64) -> bool;
    fn claim_clicks(number: isize);
    fn app_of(pid: i32) -> Option<(String, String)>;
    fn app_name(bundle: &str) -> Option<String>;
    fn app_icon(bundle: &str, pixels: u32) -> Option<RgbaImage>;
    fn ocr_languages() -> Result<Vec<String>>;
    fn ocr(image: &Path, languages: &[String]) -> Result<Vec<Seen>>;
    fn qr_codes(image: &Path) -> Result<Vec<String>>;
    fn toplevels() -> Result<Vec<Toplevel>>;
    fn capture_window(id: &str) -> Result<RgbaImage>;
    fn clip_count() -> i64;
    fn clip_read() -> Snapshot;
    fn clip_write(clip: &Clip) -> Result<i64>;
    fn clip_put(snapshot: &Snapshot) -> Result<i64>;
    fn clip_clear() -> i64;
    fn mic_access() -> MicAccess;
    /// Shows the system prompt and waits for the answer. Not for the main thread.
    fn request_mic_access() -> bool;
    /// Starts the one recording there can be. `on_end` is called, on any thread, when
    /// the system ends the stream by itself. Not for the main thread.
    fn record_start(spec: &RecordSpec, on_end: fn()) -> Result<()>;
    /// Lets the microphone through or replaces it with silence.
    fn record_mic(on: bool);
    /// Stops the recording and finishes the file. Not for the main thread.
    fn record_stop() -> Result<Recorded>;
    /// Prepares repeated captures of one rectangle, for the scrolling capture.
    fn region_open(display: u32, source: &Rect, size: (u32, u32), hide: &[isize]) -> Result<()>;
    fn region_grab() -> Result<RgbaImage>;
    fn region_close();
}

#[cfg(target_os = "macos")]
pub type Sys = super::sys::Mac;
#[cfg(not(target_os = "macos"))]
pub type Sys = super::stub::Stub;
