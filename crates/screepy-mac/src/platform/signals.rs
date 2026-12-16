use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

static HIT: AtomicBool = AtomicBool::new(false);

extern "C" fn on_signal(_signal: libc::c_int) {
    HIT.store(true, Ordering::SeqCst);
}

pub fn watch(on_quit: impl Fn() + Send + 'static) -> std::io::Result<()> {
    let handler = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
    unsafe {
        libc::signal(libc::SIGINT, handler);
        libc::signal(libc::SIGTERM, handler);
        libc::signal(libc::SIGHUP, handler);
    }
    std::thread::Builder::new()
        .name("screepy-signals".into())
        .spawn(move || {
            loop {
                std::thread::sleep(Duration::from_millis(100));
                if HIT.swap(false, Ordering::SeqCst) {
                    on_quit();
                }
            }
        })
        .map(drop)
}
