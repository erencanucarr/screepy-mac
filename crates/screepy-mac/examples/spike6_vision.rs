#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("spike6_vision runs on macOS only");
}

#[cfg(target_os = "macos")]
fn main() -> std::process::ExitCode {
    match mac::run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("spike6: {e:#}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use std::path::PathBuf;

    use anyhow::Result;
    use objc2_foundation::NSProcessInfo;
    use screepy_mac::platform::vision::{self, Level};

    pub fn run() -> Result<()> {
        println!(
            "macOS {}",
            NSProcessInfo::processInfo().operatingSystemVersionString()
        );
        for level in [Level::Accurate, Level::Fast] {
            let languages = vision::supported_languages(level)?;
            let turkish = languages.iter().any(|l| l.starts_with("tr"));
            println!(
                "{level:?}: {} languages, Turkish: {}",
                languages.len(),
                if turkish { "yes" } else { "NO" }
            );
            println!("  {}", languages.join(" "));
        }

        let mut args = std::env::args_os().skip(1);
        let Some(image) = args.next().map(PathBuf::from) else {
            println!(
                "pass an image (and optionally language codes such as tr-TR en-US) to read it"
            );
            return Ok(());
        };
        let languages: Vec<String> = args.map(|a| a.to_string_lossy().into_owned()).collect();
        let codes = languages.clone();
        let lines = vision::recognise(&image, &codes)?;
        println!(
            "-- {} line(s) from {} with languages {:?}",
            lines.len(),
            image.display(),
            codes
        );
        for line in lines {
            let boxed = line.words.iter().filter(|w| w.is_some()).count();
            println!(
                "{}  [{boxed}/{} word boxes]  dotted: {}",
                line.text,
                line.words.len(),
                screepy_core::ocr::vision::fix_dotted_i(&line.text)
            );
        }
        Ok(())
    }
}
