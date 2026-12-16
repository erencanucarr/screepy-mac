use anyhow::{Result, bail};
use objc2_core_foundation::{CFDictionary, CFNumber, CFString, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGDisplayBounds, CGDisplayCopyDisplayMode, CGDisplayMode, CGError, CGEvent,
    CGGetActiveDisplayList, CGRectMakeWithDictionaryRepresentation, CGWindowListCopyWindowInfo,
    CGWindowListOption, kCGNullWindowID, kCGWindowAlpha, kCGWindowBounds, kCGWindowLayer,
    kCGWindowNumber, kCGWindowOwnerPID,
};
use screepy_core::capture::OutputInfo;
use screepy_core::capture::desk::WindowInfo;
use screepy_core::geom::{Point, Rect};

use super::host::Display;

const MOST: usize = 32;

pub fn ids() -> Result<Vec<u32>> {
    let mut found = [0u32; MOST];
    let mut count = 0u32;
    let status = unsafe { CGGetActiveDisplayList(MOST as u32, found.as_mut_ptr(), &raw mut count) };
    if status != CGError::Success {
        bail!("cannot list the displays (CGError {})", status.0);
    }
    Ok(found[..(count as usize).min(MOST)].to_vec())
}

pub fn display(id: u32) -> Display {
    let bounds = CGDisplayBounds(id);
    let (w, h) = (bounds.size.width, bounds.size.height);
    let mode = CGDisplayCopyDisplayMode(id);
    let pixels = match mode.as_deref() {
        Some(mode) => (
            CGDisplayMode::pixel_width(Some(mode)) as u32,
            CGDisplayMode::pixel_height(Some(mode)) as u32,
        ),
        None => (w.round() as u32, h.round() as u32),
    };
    let scale = if w > 0.0 && pixels.0 > 0 {
        f64::from(pixels.0) / w
    } else {
        1.0
    };
    Display {
        id,
        output: OutputInfo {
            name: id.to_string(),
            x: bounds.origin.x,
            y: bounds.origin.y,
            width: w,
            height: h,
        },
        scale,
        pixels,
    }
}

pub fn all() -> Result<Vec<Display>> {
    let found: Vec<Display> = ids()?.into_iter().map(display).collect();
    if found.is_empty() {
        bail!("no display is active");
    }
    Ok(found)
}

pub fn pointer() -> Option<Point> {
    let event = CGEvent::new(None)?;
    let at = CGEvent::location(Some(&event));
    Some(Point::new(at.x, at.y))
}

// ---- windows

fn value<T>(dict: &CFDictionary, key: &CFString) -> Option<&'static T> {
    let key: *const CFString = key;
    let found = unsafe { dict.value(key.cast()) };
    unsafe { found.cast::<T>().as_ref() }
}

fn number(dict: &CFDictionary, key: &CFString) -> Option<f64> {
    value::<CFNumber>(dict, key)?.as_f64()
}

fn window(dict: &CFDictionary) -> Option<WindowInfo> {
    let bounds = value::<CFDictionary>(dict, unsafe { kCGWindowBounds })?;
    let mut rect = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(0.0, 0.0));
    if !unsafe { CGRectMakeWithDictionaryRepresentation(Some(bounds), &raw mut rect) } {
        return None;
    }
    Some(WindowInfo {
        id: number(dict, unsafe { kCGWindowNumber })? as u32,
        pid: number(dict, unsafe { kCGWindowOwnerPID })? as i32,
        layer: number(dict, unsafe { kCGWindowLayer })? as i64,
        alpha: number(dict, unsafe { kCGWindowAlpha }).unwrap_or(1.0),
        bounds: Rect::new(
            rect.origin.x,
            rect.origin.y,
            rect.size.width,
            rect.size.height,
        ),
    })
}

pub fn windows() -> Vec<WindowInfo> {
    let options =
        CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements;
    let Some(list) = CGWindowListCopyWindowInfo(options, kCGNullWindowID) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for i in 0..list.count() {
        let entry = unsafe { list.value_at_index(i) }.cast::<CFDictionary>();
        if let Some(found) = unsafe { entry.as_ref() }.and_then(window) {
            out.push(found);
        }
    }
    out
}
