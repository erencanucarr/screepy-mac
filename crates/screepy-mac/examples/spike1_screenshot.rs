#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("spike1_screenshot runs on macOS only");
}

#[cfg(target_os = "macos")]
fn main() -> std::process::ExitCode {
    match mac::run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("spike1: {e:#}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use std::path::PathBuf;
    use std::time::Instant;

    use anyhow::{Context, Result, bail};
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSScreen;
    use objc2_core_graphics::{
        CGDisplayBounds, CGDisplayPixelsHigh, CGDisplayPixelsWide, CGMainDisplayID,
    };
    use screepy_core::capture::{bounds, compose, sharpest};
    use screepy_core::files::write_png;
    use screepy_mac::platform::{capture, coords, permissions, runloop};

    pub fn run() -> Result<()> {
        let mtm = MainThreadMarker::new().context("not on the main thread")?;
        let dir = std::env::args_os().nth(1).map_or_else(
            || std::env::temp_dir().join("screepy-spike1"),
            PathBuf::from,
        );
        std::fs::create_dir_all(&dir)?;
        runloop::accessory(mtm);

        println!(
            "screen recording allowed: {}",
            permissions::screen_capture_allowed()
        );
        if !permissions::screen_capture_allowed() {
            permissions::request_screen_capture();
            bail!(
                "allow screen recording for the terminal in System Settings > Privacy & Security, \
                 restart the terminal and run the spike again"
            );
        }

        println!("main display: {}", CGMainDisplayID());
        println!("-- NSScreen (AppKit, origin bottom-left of the primary screen)");
        for screen in NSScreen::screens(mtm) {
            let f = screen.frame();
            println!(
                "  {:<24} frame {:>7.1},{:>7.1} {:>6.1}x{:<6.1} scale {}",
                screen.localizedName().to_string(),
                f.origin.x,
                f.origin.y,
                f.size.width,
                f.size.height,
                screen.backingScaleFactor()
            );
        }

        let began = Instant::now();
        let shots = runloop::run_blocking(mtm, capture::grab_displays)
            .context("the capture thread died")??;
        println!(
            "captured {} display(s) in {} ms",
            shots.len(),
            began.elapsed().as_millis()
        );

        println!("-- ScreenCaptureKit (points, origin top-left of the primary screen)");
        let mut good = true;
        for shot in &shots {
            let o = &shot.output;
            let cg = CGDisplayBounds(shot.display);
            let want = (
                coords::pixels(o.width, shot.scale),
                coords::pixels(o.height, shot.scale),
            );
            let got = shot.image.dimensions();
            good &= want == got;
            println!(
                "  display {:<10} frame {:>7.1},{:>7.1} {:>6.1}x{:<6.1} scale {} image {}x{} expected {}x{} {}",
                o.name,
                o.x,
                o.y,
                o.width,
                o.height,
                shot.scale,
                got.0,
                got.1,
                want.0,
                want.1,
                if want == got { "ok" } else { "MISMATCH" }
            );
            println!(
                "  {:<18} CGDisplayBounds {:>7.1},{:>7.1} {:>6.1}x{:<6.1} mode pixels {}x{}",
                "",
                cg.origin.x,
                cg.origin.y,
                cg.size.width,
                cg.size.height,
                CGDisplayPixelsWide(shot.display),
                CGDisplayPixelsHigh(shot.display)
            );
            let file = dir.join(format!("display-{}.png", o.name));
            write_png(&file, &shot.image)?;
            println!("  wrote {}", file.display());
        }

        let parts: Vec<_> = shots.iter().map(|s| (&s.output, &s.image)).collect();
        let k = sharpest(&parts);
        let all = bounds(shots.iter().map(|s| &s.output));
        let began = Instant::now();
        let desktop = compose(&parts, k);
        let file = dir.join("desktop.png");
        write_png(&file, &desktop)?;
        println!(
            "desktop bounds {},{} {}x{} at scale {k}: {}x{} px, composed in {} ms, wrote {}",
            all.x,
            all.y,
            all.w,
            all.h,
            desktop.width(),
            desktop.height(),
            began.elapsed().as_millis(),
            file.display()
        );
        if !good {
            bail!("at least one image size does not match frame x scale");
        }
        Ok(())
    }
}
