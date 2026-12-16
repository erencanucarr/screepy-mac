#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("spike4_hotkey runs on macOS only");
}

#[cfg(target_os = "macos")]
fn main() -> std::process::ExitCode {
    match mac::run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("spike4: {e:#}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use std::sync::atomic::{AtomicU32, Ordering};

    use anyhow::{Context, Result};
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSApplication;
    use screepy_mac::platform::hotkey::{self, HotKey};
    use screepy_mac::platform::{runloop, window};

    const PRESSES: u32 = 5;
    static COUNT: AtomicU32 = AtomicU32::new(0);

    fn pressed(id: u32) {
        let n = COUNT.fetch_add(1, Ordering::SeqCst) + 1;
        println!(
            "hot key {id} pressed ({n}/{PRESSES}), frontmost app: {}",
            window::frontmost_app().unwrap_or_else(|| "?".into())
        );
        if n >= PRESSES {
            std::process::exit(0);
        }
    }

    pub fn run() -> Result<()> {
        let mtm = MainThreadMarker::new().context("not on the main thread")?;
        runloop::accessory(mtm);
        hotkey::install(pressed)?;

        let wanted = [
            (
                1,
                "option+shift+1",
                hotkey::KEY_1,
                hotkey::OPTION | hotkey::SHIFT,
            ),
            (
                2,
                "cmd+shift+4 (system screenshot)",
                hotkey::KEY_4,
                hotkey::CMD | hotkey::SHIFT,
            ),
            (
                3,
                "control+option+cmd+5",
                hotkey::KEY_5,
                hotkey::CONTROL | hotkey::OPTION | hotkey::CMD,
            ),
        ];
        let mut held = Vec::new();
        for (id, name, key, modifiers) in wanted {
            match HotKey::register(id, key, modifiers) {
                Ok(hot_key) => {
                    println!("registered {id}: {name}");
                    held.push(hot_key);
                }
                Err(e) => println!("not registered {id}: {name}: {e:#}"),
            }
        }
        println!(
            "press the shortcuts from any application; exits after {PRESSES} presses or ctrl+c"
        );
        NSApplication::sharedApplication(mtm).run();
        drop(held);
        Ok(())
    }
}
