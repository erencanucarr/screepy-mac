use objc2_core_graphics::{CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess};

pub fn screen_capture_allowed() -> bool {
    CGPreflightScreenCaptureAccess()
}

pub fn request_screen_capture() -> bool {
    CGRequestScreenCaptureAccess()
}
