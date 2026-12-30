use std::sync::mpsc;

use anyhow::{Context, Result, anyhow};
use block2::RcBlock;
use image::RgbaImage;
use objc2::AllocAnyThread;
use objc2::rc::Retained;
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGColorSpace, CGContext, CGImage, CGImageAlphaInfo, kCGColorSpaceSRGB,
};
use objc2_foundation::{NSArray, NSError};
use objc2_screen_capture_kit::{
    SCContentFilter, SCDisplay, SCScreenshotManager, SCShareableContent, SCStreamConfiguration,
};
use screepy_core::capture::OutputInfo;
use screepy_core::geom::Rect;
use screepy_core::window::Toplevel;

use super::coords;
use super::reply::{Carry, describe, wait};

pub struct Shot {
    pub display: u32,
    pub output: OutputInfo,
    pub scale: f64,
    pub image: RgbaImage,
}

pub fn shareable() -> Result<Retained<SCShareableContent>> {
    let (tx, rx) = mpsc::channel();
    let handler = RcBlock::new(
        move |content: *mut SCShareableContent, error: *mut NSError| {
            let found = unsafe { Retained::retain(content) }
                .map(Carry)
                .ok_or_else(|| describe(error).unwrap_or_else(|| "no content".into()));
            let _ = tx.send(found);
        },
    );
    unsafe { SCShareableContent::getShareableContentWithCompletionHandler(&handler) };
    let Carry(content) =
        wait(&rx, "shareable content")?.map_err(|e| anyhow!("cannot list the displays: {e}"))?;
    Ok(content)
}

pub fn output_of(display: &SCDisplay) -> OutputInfo {
    let frame = unsafe { display.frame() };
    OutputInfo {
        name: unsafe { display.displayID() }.to_string(),
        x: frame.origin.x,
        y: frame.origin.y,
        width: frame.size.width,
        height: frame.size.height,
    }
}

pub fn rgba(image: &CGImage) -> Result<RgbaImage> {
    let (w, h) = (CGImage::width(Some(image)), CGImage::height(Some(image)));
    if w == 0 || h == 0 {
        return Err(anyhow!("the captured image is empty"));
    }
    let mut pixels = vec![0u8; w * h * 4];
    let space = unsafe { CGColorSpace::with_name(Some(kCGColorSpaceSRGB)) }
        .context("cannot create the sRGB colour space")?;
    let context = unsafe {
        CGBitmapContextCreate(
            pixels.as_mut_ptr().cast(),
            w,
            h,
            8,
            w * 4,
            Some(&space),
            CGImageAlphaInfo::PremultipliedLast.0,
        )
    }
    .context("cannot create a bitmap context")?;
    let whole = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(w as f64, h as f64));
    CGContext::draw_image(Some(&context), whole, Some(image));
    drop(context);
    let (w, h) = (u32::try_from(w)?, u32::try_from(h)?);
    RgbaImage::from_raw(w, h, pixels).context("the pixel buffer has the wrong size")
}

pub fn grab_display(display: &SCDisplay) -> Result<Shot> {
    let output = output_of(display);
    let none = NSArray::new();
    let filter = unsafe {
        SCContentFilter::initWithDisplay_excludingWindows(SCContentFilter::alloc(), display, &none)
    };
    let scale = f64::from(unsafe { filter.pointPixelScale() });
    let config = unsafe { SCStreamConfiguration::new() };
    unsafe {
        config.setWidth(coords::pixels(output.width, scale) as usize);
        config.setHeight(coords::pixels(output.height, scale) as usize);
        config.setShowsCursor(false);
        config.setColorSpaceName(kCGColorSpaceSRGB);
    }
    let (tx, rx) = mpsc::channel();
    let handler = RcBlock::new(move |image: *mut CGImage, error: *mut NSError| {
        let converted = match unsafe { image.as_ref() } {
            Some(image) => rgba(image).map_err(|e| format!("{e:#}")),
            None => Err(describe(error).unwrap_or_else(|| "no image".into())),
        };
        let _ = tx.send(converted);
    });
    unsafe {
        SCScreenshotManager::captureImageWithFilter_configuration_completionHandler(
            &filter,
            &config,
            Some(&handler),
        );
    }
    let image = wait(&rx, "screenshot")?
        .map_err(|e| anyhow!("cannot capture display {}: {e}", output.name))?;
    Ok(Shot {
        display: unsafe { display.displayID() },
        output,
        scale,
        image,
    })
}

pub fn grab_displays() -> Result<Vec<Shot>> {
    let content = shareable()?;
    let displays = unsafe { content.displays() };
    displays.iter().map(|d| grab_display(&d)).collect()
}

// ---- frames for the overlay

use std::sync::Mutex;
use std::sync::mpsc::Receiver;
use std::time::Instant;

use objc2_core_graphics::CGImageByteOrderInfo;

use super::host::Frame;

type Pixels = std::result::Result<(u32, u32, Vec<u8>), String>;

static CONTENT: Mutex<Option<Carry<Retained<SCShareableContent>>>> = Mutex::new(None);

pub fn bgra(image: &CGImage) -> Result<(u32, u32, Vec<u8>)> {
    let (w, h) = (CGImage::width(Some(image)), CGImage::height(Some(image)));
    if w == 0 || h == 0 {
        return Err(anyhow!("the captured image is empty"));
    }
    let mut pixels = vec![0u8; w * h * 4];
    let space = unsafe { CGColorSpace::with_name(Some(kCGColorSpaceSRGB)) }
        .context("cannot create the sRGB colour space")?;
    let layout = CGImageAlphaInfo::PremultipliedFirst.0 | CGImageByteOrderInfo::Order32Little.0;
    let context = unsafe {
        CGBitmapContextCreate(
            pixels.as_mut_ptr().cast(),
            w,
            h,
            8,
            w * 4,
            Some(&space),
            layout,
        )
    }
    .context("cannot create a bitmap context")?;
    let whole = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(w as f64, h as f64));
    CGContext::draw_image(Some(&context), whole, Some(image));
    drop(context);
    Ok((u32::try_from(w)?, u32::try_from(h)?, pixels))
}

struct Pending {
    display: u32,
    output: OutputInfo,
    scale: f64,
    pixels: Receiver<Pixels>,
}

fn start(display: &SCDisplay) -> Pending {
    let output = output_of(display);
    let none = NSArray::new();
    let filter = unsafe {
        SCContentFilter::initWithDisplay_excludingWindows(SCContentFilter::alloc(), display, &none)
    };
    let scale = f64::from(unsafe { filter.pointPixelScale() });
    let config = unsafe { SCStreamConfiguration::new() };
    unsafe {
        config.setWidth(coords::pixels(output.width, scale) as usize);
        config.setHeight(coords::pixels(output.height, scale) as usize);
        config.setShowsCursor(false);
        config.setColorSpaceName(kCGColorSpaceSRGB);
    }
    let (tx, rx) = mpsc::channel();
    let handler = RcBlock::new(move |image: *mut CGImage, error: *mut NSError| {
        let converted = match unsafe { image.as_ref() } {
            Some(image) => bgra(image).map_err(|e| format!("{e:#}")),
            None => Err(describe(error).unwrap_or_else(|| "no image".into())),
        };
        let _ = tx.send(converted);
    });
    unsafe {
        SCScreenshotManager::captureImageWithFilter_configuration_completionHandler(
            &filter,
            &config,
            Some(&handler),
        );
    }
    Pending {
        display: unsafe { display.displayID() },
        output,
        scale,
        pixels: rx,
    }
}

fn frames_of(content: &SCShareableContent) -> Result<Vec<Frame>> {
    let displays = unsafe { content.displays() };
    let pending: Vec<Pending> = displays.iter().map(|d| start(&d)).collect();
    if pending.is_empty() {
        return Err(anyhow!("no display to capture"));
    }
    let mut out = Vec::new();
    for p in pending {
        let (width, height, bgra) = wait(&p.pixels, "screenshot")?
            .map_err(|e| anyhow!("cannot capture display {}: {e}", p.output.name))?;
        out.push(Frame {
            display: p.display,
            output: p.output,
            scale: p.scale,
            width,
            height,
            bgra,
        });
    }
    Ok(out)
}

fn frame_of(output: &OutputInfo) -> Rect {
    Rect::new(output.x, output.y, output.width, output.height)
}

fn current(content: &SCShareableContent) -> bool {
    let Ok(ids) = super::displays::ids() else {
        return false;
    };
    let active: Vec<(u32, Rect)> = ids
        .into_iter()
        .map(|id| (id, frame_of(&super::displays::display(id).output)))
        .collect();
    let known: Vec<(u32, Rect)> = unsafe { content.displays() }
        .iter()
        .map(|d| (unsafe { d.displayID() }, frame_of(&output_of(&d))))
        .collect();
    coords::same_layout(&known, &active)
}

fn keep(content: Retained<SCShareableContent>) {
    if let Ok(mut slot) = CONTENT.lock() {
        *slot = Some(Carry(content));
    }
}

pub fn prepare() {
    match shareable() {
        Ok(content) => keep(content),
        Err(e) => screepy_core::log_warn!("cannot prepare the capture: {e:#}"),
    }
}

pub fn grab_frames() -> Result<Vec<Frame>> {
    let start = Instant::now();
    let cached = CONTENT.lock().ok().and_then(|mut slot| slot.take());
    if let Some(Carry(content)) = cached
        && current(&content)
    {
        match frames_of(&content) {
            Ok(frames) => {
                screepy_core::log_info!(
                    "capture: {} display(s) in {} ms (cached display list)",
                    frames.len(),
                    start.elapsed().as_millis()
                );
                keep(content);
                return Ok(frames);
            }
            Err(e) => screepy_core::log_warn!("capture with the cached display list failed: {e:#}"),
        }
    }
    let content = shareable()?;
    let listed = start.elapsed().as_millis();
    let frames = frames_of(&content)?;
    screepy_core::log_info!(
        "capture: {} display(s) in {} ms (display list took {listed} ms)",
        frames.len(),
        start.elapsed().as_millis()
    );
    keep(content);
    Ok(frames)
}

// ---- recordings

/// A filter for one display that leaves out some of Screepy's own windows, named by
/// their window numbers. When one of them is not listed yet, all of Screepy's windows
/// are left out instead.
pub fn filter_without(display: u32, hide: &[isize]) -> Result<Retained<SCContentFilter>> {
    let content = shareable()?;
    let displays = unsafe { content.displays() };
    let display = displays
        .iter()
        .find(|d| unsafe { d.displayID() } == display)
        .with_context(|| format!("display {display} is not connected"))?;
    let listed = unsafe { content.windows() };
    let hidden: Vec<_> = listed
        .iter()
        .filter(|w| hide.contains(&(unsafe { w.windowID() } as isize)))
        .collect();
    if hidden.len() == hide.len() {
        let hidden = NSArray::from_retained_slice(&hidden);
        return Ok(unsafe {
            SCContentFilter::initWithDisplay_excludingWindows(
                SCContentFilter::alloc(),
                &display,
                &hidden,
            )
        });
    }
    screepy_core::log_warn!(
        "{} of {} windows to hide are not listed, hiding all of Screepy's windows",
        hide.len() - hidden.len(),
        hide.len()
    );
    let own = i32::try_from(std::process::id()).unwrap_or(-1);
    let apps: Vec<_> = unsafe { content.applications() }
        .iter()
        .filter(|a| unsafe { a.processID() } == own)
        .collect();
    let apps = NSArray::from_retained_slice(&apps);
    let none = NSArray::new();
    Ok(unsafe {
        SCContentFilter::initWithDisplay_excludingApplications_exceptingWindows(
            SCContentFilter::alloc(),
            &display,
            &apps,
            &none,
        )
    })
}

// ---- single windows

const MIN_WINDOW: f64 = 40.0;

pub fn toplevels() -> Result<Vec<Toplevel>> {
    let content = shareable()?;
    let own = i32::try_from(std::process::id()).unwrap_or(-1);
    let mut out = Vec::new();
    for window in unsafe { content.windows() }.iter() {
        let Some(app) = (unsafe { window.owningApplication() }) else {
            continue;
        };
        let frame = unsafe { window.frame() };
        let title = unsafe { window.title() }
            .map(|t| t.to_string())
            .unwrap_or_default();
        let skip = unsafe { window.windowLayer() } != 0
            || unsafe { app.processID() } == own
            || title.is_empty()
            || frame.size.width < MIN_WINDOW
            || frame.size.height < MIN_WINDOW;
        if skip {
            continue;
        }
        out.push(Toplevel {
            id: unsafe { window.windowID() }.to_string(),
            app_id: unsafe { app.bundleIdentifier() }.to_string(),
            title,
        });
    }
    Ok(out)
}

pub fn grab_window(id: &str) -> Result<RgbaImage> {
    let content = shareable()?;
    let windows = unsafe { content.windows() };
    let window = windows
        .iter()
        .find(|w| unsafe { w.windowID() }.to_string() == id)
        .with_context(|| format!("window {id} is gone"))?;
    let filter = unsafe {
        SCContentFilter::initWithDesktopIndependentWindow(SCContentFilter::alloc(), &window)
    };
    let scale = f64::from(unsafe { filter.pointPixelScale() });
    let rect = unsafe { filter.contentRect() };
    let config = unsafe { SCStreamConfiguration::new() };
    unsafe {
        config.setWidth(coords::pixels(rect.size.width, scale) as usize);
        config.setHeight(coords::pixels(rect.size.height, scale) as usize);
        config.setShowsCursor(false);
        config.setIgnoreShadowsSingleWindow(true);
        config.setColorSpaceName(kCGColorSpaceSRGB);
    }
    let (tx, rx) = mpsc::channel();
    let handler = RcBlock::new(move |image: *mut CGImage, error: *mut NSError| {
        let converted = match unsafe { image.as_ref() } {
            Some(image) => rgba(image).map_err(|e| format!("{e:#}")),
            None => Err(describe(error).unwrap_or_else(|| "no image".into())),
        };
        let _ = tx.send(converted);
    });
    unsafe {
        SCScreenshotManager::captureImageWithFilter_configuration_completionHandler(
            &filter,
            &config,
            Some(&handler),
        );
    }
    wait(&rx, "window screenshot")?.map_err(|e| anyhow!("cannot capture window {id}: {e}"))
}
