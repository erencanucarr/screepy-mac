use std::ffi::c_void;
use std::ptr;
use std::sync::OnceLock;

use anyhow::{Result, bail};

pub use super::keycodes::{CMD, CONTROL, OPTION, SHIFT};

pub const KEY_1: u32 = 0x12;
pub const KEY_2: u32 = 0x13;
pub const KEY_3: u32 = 0x14;
pub const KEY_4: u32 = 0x15;
pub const KEY_5: u32 = 0x17;

const SIGNATURE: u32 = u32::from_be_bytes(*b"scrp");
const CLASS_KEYBOARD: u32 = u32::from_be_bytes(*b"keyb");
const HOT_KEY_PRESSED: u32 = 5;
const PARAM_DIRECT_OBJECT: u32 = u32::from_be_bytes(*b"----");
const TYPE_HOT_KEY_ID: u32 = u32::from_be_bytes(*b"hkid");
const HOT_KEY_EXISTS: i32 = -9878;

// ---- carbon

type OsStatus = i32;
type Handler = extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> OsStatus;

#[repr(C)]
#[derive(Clone, Copy)]
struct EventTypeSpec {
    class: u32,
    kind: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct EventHotKeyId {
    signature: u32,
    id: u32,
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn GetApplicationEventTarget() -> *mut c_void;
    fn InstallEventHandler(
        target: *mut c_void,
        handler: Handler,
        count: usize,
        list: *const EventTypeSpec,
        user_data: *mut c_void,
        out: *mut *mut c_void,
    ) -> OsStatus;
    fn RegisterEventHotKey(
        key_code: u32,
        modifiers: u32,
        id: EventHotKeyId,
        target: *mut c_void,
        options: u32,
        out: *mut *mut c_void,
    ) -> OsStatus;
    fn UnregisterEventHotKey(hot_key: *mut c_void) -> OsStatus;
    fn GetEventParameter(
        event: *mut c_void,
        name: u32,
        kind: u32,
        actual_kind: *mut u32,
        size: usize,
        actual_size: *mut usize,
        data: *mut c_void,
    ) -> OsStatus;
}

// ---- handler

static ON_PRESS: OnceLock<fn(u32)> = OnceLock::new();

extern "C" fn pressed(_call: *mut c_void, event: *mut c_void, _data: *mut c_void) -> OsStatus {
    let mut id = EventHotKeyId::default();
    let status = unsafe {
        GetEventParameter(
            event,
            PARAM_DIRECT_OBJECT,
            TYPE_HOT_KEY_ID,
            ptr::null_mut(),
            size_of::<EventHotKeyId>(),
            ptr::null_mut(),
            (&raw mut id).cast(),
        )
    };
    if status == 0
        && id.signature == SIGNATURE
        && let Some(on_press) = ON_PRESS.get()
    {
        on_press(id.id);
    }
    0
}

pub fn install(on_press: fn(u32)) -> Result<()> {
    if ON_PRESS.set(on_press).is_err() {
        bail!("the hot key handler is already installed");
    }
    let spec = EventTypeSpec {
        class: CLASS_KEYBOARD,
        kind: HOT_KEY_PRESSED,
    };
    let status = unsafe {
        InstallEventHandler(
            GetApplicationEventTarget(),
            pressed,
            1,
            &raw const spec,
            ptr::null_mut(),
            ptr::null_mut(),
        )
    };
    if status != 0 {
        bail!("cannot install the hot key handler (OSStatus {status})");
    }
    Ok(())
}

// ---- hot keys

pub struct HotKey(*mut c_void);

impl HotKey {
    pub fn register(id: u32, key_code: u32, modifiers: u32) -> Result<HotKey> {
        let mut out = ptr::null_mut();
        let status = unsafe {
            RegisterEventHotKey(
                key_code,
                modifiers,
                EventHotKeyId {
                    signature: SIGNATURE,
                    id,
                },
                GetApplicationEventTarget(),
                0,
                &raw mut out,
            )
        };
        match status {
            0 => Ok(HotKey(out)),
            HOT_KEY_EXISTS => bail!("the shortcut is already taken by another application"),
            other => bail!("cannot register the shortcut (OSStatus {other})"),
        }
    }
}

impl Drop for HotKey {
    fn drop(&mut self) {
        unsafe { UnregisterEventHotKey(self.0) };
    }
}
