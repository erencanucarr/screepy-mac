use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};
use screepy_core::cli::BUNDLE_ID;

pub fn bundle_of(exe: &Path) -> Option<PathBuf> {
    let macos = exe.parent()?;
    let contents = macos.parent()?;
    let bundle = contents.parent()?;
    let inside = macos.file_name()? == "MacOS"
        && contents.file_name()? == "Contents"
        && bundle.extension()? == "app";
    inside.then(|| bundle.to_owned())
}

pub fn open_args(bundle: Option<&Path>) -> Vec<OsString> {
    let mut out: Vec<OsString> = vec!["-g".into()];
    match bundle {
        Some(path) => {
            out.push("-a".into());
            out.push(path.into());
        }
        None => {
            out.push("-b".into());
            out.push(BUNDLE_ID.into());
        }
    }
    out.push("--args".into());
    out.push("daemon".into());
    out
}

pub fn start_daemon() -> Result<()> {
    let exe = std::env::current_exe()
        .ok()
        .map(|p| p.canonicalize().unwrap_or(p));
    let bundle = exe.as_deref().and_then(bundle_of);
    let status = Command::new("/usr/bin/open")
        .args(open_args(bundle.as_deref()))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .status()
        .context("cannot run /usr/bin/open")?;
    if !status.success() {
        bail!(
            "cannot start Screepy.app ({status}); build it with tools/bundle.sh and open it once"
        );
    }
    Ok(())
}

pub fn open_text(path: &Path) -> Result<()> {
    let status = Command::new("/usr/bin/open")
        .arg("-t")
        .arg(path)
        .stdin(Stdio::null())
        .status()
        .context("cannot run /usr/bin/open")?;
    if !status.success() {
        bail!("cannot open {} in a text editor ({status})", path.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_bundle_around_the_binary() {
        assert_eq!(
            bundle_of(Path::new(
                "/Applications/Screepy.app/Contents/MacOS/screepy"
            )),
            Some(PathBuf::from("/Applications/Screepy.app"))
        );
        assert_eq!(
            bundle_of(Path::new("/Users/a/screepy/target/debug/screepy")),
            None
        );
        assert_eq!(
            bundle_of(Path::new("/x/Screepy.app/Contents/Resources/screepy")),
            None
        );
        assert_eq!(bundle_of(Path::new("screepy")), None);
    }

    #[test]
    fn opens_its_own_bundle_or_falls_back_to_the_bundle_id() {
        let own = open_args(Some(Path::new("/A/Screepy.app")));
        assert_eq!(own, ["-g", "-a", "/A/Screepy.app", "--args", "daemon"]);
        let any = open_args(None);
        assert_eq!(any, ["-g", "-b", "dev.screepy.Screepy", "--args", "daemon"]);
    }
}
