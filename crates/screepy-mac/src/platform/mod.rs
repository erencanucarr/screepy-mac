pub mod coords;
pub mod host;
pub mod keycodes;
pub mod launch;
pub mod signals;

#[cfg(not(target_os = "macos"))]
pub mod stub;

#[cfg(target_os = "macos")]
pub mod capture;
#[cfg(target_os = "macos")]
pub mod clipboard;
#[cfg(target_os = "macos")]
pub mod displays;
#[cfg(target_os = "macos")]
pub mod drag;
#[cfg(target_os = "macos")]
pub mod hotkey;
#[cfg(target_os = "macos")]
pub mod icons;
#[cfg(target_os = "macos")]
pub mod login;
#[cfg(target_os = "macos")]
pub mod mic;
#[cfg(target_os = "macos")]
pub mod notify;
#[cfg(target_os = "macos")]
pub mod permissions;
#[cfg(target_os = "macos")]
pub mod runloop;
#[cfg(target_os = "macos")]
pub mod shortcuts;
#[cfg(target_os = "macos")]
pub mod spaces;
#[cfg(target_os = "macos")]
pub mod status_item;
#[cfg(target_os = "macos")]
pub mod stream;
#[cfg(target_os = "macos")]
pub mod sys;
#[cfg(target_os = "macos")]
pub mod system;
#[cfg(target_os = "macos")]
pub mod vision;
#[cfg(target_os = "macos")]
pub mod window;
#[cfg(target_os = "macos")]
pub mod writer;

#[cfg(target_os = "macos")]
mod reply;

pub use host::{Host, Sys};
