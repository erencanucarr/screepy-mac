use image::RgbaImage;
use image::imageops::{self, FilterType};
use objc2::AnyThread;
use objc2::rc::autoreleasepool;
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSWorkspace};
use objc2_foundation::{NSDictionary, NSPoint, NSRect, NSSize, NSString};

pub fn of_bundle(bundle: &str, pixels: u32) -> Option<RgbaImage> {
    autoreleasepool(|_| {
        let workspace = NSWorkspace::sharedWorkspace();
        let url = workspace.URLForApplicationWithBundleIdentifier(&NSString::from_str(bundle))?;
        let path = url.path()?;
        let icon = workspace.iconForFile(&path);
        let side = f64::from(pixels);
        let mut wanted = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(side, side));
        let picture =
            unsafe { icon.CGImageForProposedRect_context_hints(&mut wanted, None, None) }?;
        let rep = NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), &picture);
        let png = unsafe {
            rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
        }?;
        let decoded = image::load_from_memory_with_format(&png.to_vec(), image::ImageFormat::Png)
            .ok()?
            .to_rgba8();
        Some(fit(decoded, pixels))
    })
}

fn fit(icon: RgbaImage, pixels: u32) -> RgbaImage {
    if icon.width() <= pixels || pixels == 0 {
        return icon;
    }
    let height = (u64::from(icon.height()) * u64::from(pixels) / u64::from(icon.width())).max(1);
    let height = u32::try_from(height).unwrap_or(pixels);
    if icon.width() / pixels >= 2 {
        imageops::thumbnail(&icon, pixels, height)
    } else {
        imageops::resize(&icon, pixels, height, FilterType::Triangle)
    }
}
