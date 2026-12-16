use std::sync::mpsc;
use std::time::Duration;

use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
use objc2_foundation::{NSDate, NSRunLoop};

pub fn accessory(mtm: MainThreadMarker) {
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
}

pub fn pump(slice: Duration) {
    let until = NSDate::dateWithTimeIntervalSinceNow(slice.as_secs_f64());
    NSRunLoop::currentRunLoop().runUntilDate(&until);
}

pub fn run_blocking<T: Send + 'static>(
    _mtm: MainThreadMarker,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(work());
    });
    loop {
        match rx.try_recv() {
            Ok(value) => return Some(value),
            Err(mpsc::TryRecvError::Disconnected) => return None,
            Err(mpsc::TryRecvError::Empty) => pump(Duration::from_millis(20)),
        }
    }
}
