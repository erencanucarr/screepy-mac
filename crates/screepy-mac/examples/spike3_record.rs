#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("spike3_record runs on macOS only");
}

#[cfg(target_os = "macos")]
fn main() -> std::process::ExitCode {
    match mac::run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("spike3: {e:#}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use std::path::PathBuf;
    use std::time::Duration;

    use anyhow::{Context, Result, bail};
    use objc2::MainThreadMarker;
    use objc2_core_graphics::CGMainDisplayID;
    use screepy_core::geom::Rect;
    use screepy_core::record;
    use screepy_mac::platform::host::{RecordSpec, Target};
    use screepy_mac::platform::stream::Stream;
    use screepy_mac::platform::{permissions, runloop};

    pub fn run() -> Result<()> {
        let mtm = MainThreadMarker::new().context("not on the main thread")?;
        let mut args = std::env::args_os().skip(1);
        let path = args.next().map_or_else(
            || std::env::temp_dir().join("screepy-spike3.mp4"),
            PathBuf::from,
        );
        let seconds: u64 = match args.next() {
            Some(s) => s
                .to_string_lossy()
                .parse()
                .context("seconds must be a number")?,
            None => 5,
        };
        runloop::accessory(mtm);
        if !permissions::screen_capture_allowed() {
            permissions::request_screen_capture();
            bail!(
                "allow screen recording for the terminal in System Settings > Privacy & Security, \
                 restart the terminal and run the spike again"
            );
        }

        let size = (1600, 1200);
        let request = RecordSpec {
            display: CGMainDisplayID(),
            source: Rect::new(100.0, 100.0, 800.0, 600.0),
            size,
            fps: 30,
            system: true,
            mic: false,
            target: Target::Mp4 {
                bit_rate: record::bit_rate(20, size, 30),
            },
            path: path.clone(),
            hide: Vec::new(),
        };
        println!(
            "recording {}x{} points at {},{} of display {} for {seconds} s with system audio; play a sound now",
            request.source.w, request.source.h, request.source.x, request.source.y, request.display
        );
        let written = runloop::run_blocking(mtm, move || -> Result<_> {
            let stream = Stream::start(&request, || {})?;
            std::thread::sleep(Duration::from_secs(seconds));
            stream.stop()
        })
        .context("the recording thread died")??;

        let bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        println!(
            "video frames {} (dropped {}), audio buffers {}, {} bytes",
            written.frames, written.dropped, written.audio, bytes
        );
        println!("wrote {}", path.display());
        if written.frames == 0 || bytes == 0 {
            bail!("the file has no video");
        }
        if written.audio == 0 {
            bail!("no audio buffer arrived");
        }
        Ok(())
    }
}
