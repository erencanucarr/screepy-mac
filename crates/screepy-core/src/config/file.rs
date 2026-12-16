use std::path::Path;
use std::time::{Duration, SystemTime};

use anyhow::{Context, Result};

use super::check::{Diagnostic, check, has_errors};
use super::template::template;

pub fn shown(path: &Path) -> String {
    let home = dirs::home_dir();
    match home.as_deref().and_then(|h| path.strip_prefix(h).ok()) {
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

pub fn report(shown: &str, found: &[Diagnostic]) -> String {
    let mut out = format!("{shown}:\n");
    for d in found {
        out.push_str(&format!("  {d}\n"));
    }
    out
}

pub fn check_text(shown: &str, text: Option<&str>) -> (String, bool) {
    let Some(text) = text else {
        return (
            format!(
                "{shown} does not exist, so screepy uses its defaults. Create it with: screepy config\n"
            ),
            true,
        );
    };
    let found = check(text);
    if found.is_empty() {
        return (format!("{shown} is valid.\n"), true);
    }
    let mut out = report(shown, &found);
    let errors = has_errors(&found);
    out.push_str(if errors {
        "screepy does not load this file until the errors are fixed.\n"
    } else {
        "Warnings only: screepy loads this file.\n"
    });
    (out, !errors)
}

pub fn read_optional(path: &Path) -> Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("cannot read {}", path.display())),
    }
}

pub fn check_file(path: &Path) -> Result<(String, bool)> {
    let text = read_optional(path)?;
    Ok(check_text(&shown(path), text.as_deref()))
}

pub fn ensure(path: &Path, pictures: &str, videos: &str) -> Result<bool> {
    if std::fs::symlink_metadata(path).is_ok() {
        return Ok(false);
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    }
    crate::files::write_atomic(path, template(pictures, videos).as_bytes())?;
    Ok(true)
}

pub fn editor(visual: Option<&str>, editor: Option<&str>) -> Option<String> {
    [visual, editor]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|v| !v.is_empty())
        .map(str::to_owned)
}

pub fn editor_command(editor: &str, file: &Path) -> std::process::Command {
    let mut cmd = std::process::Command::new("sh");
    cmd.arg("-c")
        .arg(format!("{editor} \"$1\""))
        .arg("sh")
        .arg(file);
    cmd
}

pub const RETURNED_AT_ONCE: &str = "The editor returned immediately. If it opens in a separate \
window, set EDITOR to wait for it, for example \"code --wait\".";

// ---- watching

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub modified: Option<SystemTime>,
    pub len: u64,
}

pub fn stamp(path: &Path) -> Option<Stamp> {
    let meta = std::fs::metadata(path).ok()?;
    Some(Stamp {
        modified: meta.modified().ok(),
        len: meta.len(),
    })
}

pub struct Watch {
    seen: Option<Stamp>,
    pending: Option<Option<Stamp>>,
}

impl Watch {
    pub fn new(now: Option<Stamp>) -> Self {
        Self {
            seen: now,
            pending: None,
        }
    }

    pub fn poll(&mut self, now: Option<Stamp>) -> bool {
        if now == self.seen {
            self.pending = None;
            return false;
        }
        if self.pending == Some(now) {
            self.seen = now;
            self.pending = None;
            return true;
        }
        self.pending = Some(now);
        false
    }
}

pub const POLL: Duration = Duration::from_millis(400);

pub fn watch(path: std::path::PathBuf, on_change: impl Fn() + Send + 'static) -> Result<()> {
    std::thread::Builder::new()
        .name("screepy-config".into())
        .spawn(move || {
            let mut watch = Watch::new(stamp(&path));
            loop {
                std::thread::sleep(POLL);
                if watch.poll(stamp(&path)) {
                    on_change();
                }
            }
        })
        .map(drop)
        .context("cannot start the config watcher")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(secs: u64, len: u64) -> Option<Stamp> {
        Some(Stamp {
            modified: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(secs)),
            len,
        })
    }

    #[test]
    fn a_change_is_reported_once_it_has_settled() {
        let mut w = Watch::new(at(1, 10));
        assert!(!w.poll(at(1, 10)));
        assert!(!w.poll(at(2, 4)));
        assert!(!w.poll(at(3, 12)));
        assert!(w.poll(at(3, 12)));
        assert!(!w.poll(at(3, 12)));
        assert!(!w.poll(None));
        assert!(w.poll(None));
        assert!(!w.poll(at(4, 1)));
        assert!(!w.poll(None));
        assert!(!w.poll(None));
        let mut fresh = Watch::new(None);
        assert!(!fresh.poll(None));
        assert!(!fresh.poll(at(5, 3)));
        assert!(fresh.poll(at(5, 3)));
    }

    #[test]
    fn check_reports_follow_the_linux_wording() {
        let (missing, ok) = check_text("~/c.toml", None);
        assert!(ok);
        assert!(missing.starts_with("~/c.toml does not exist, so screepy uses its defaults."));
        assert_eq!(
            check_text("~/c.toml", Some("")),
            ("~/c.toml is valid.\n".into(), true)
        );
        let (warned, ok) = check_text("~/c.toml", Some("[gif]\nfps = 99\n"));
        assert!(ok);
        assert!(warned.starts_with("~/c.toml:\n  line 2: "));
        assert!(warned.ends_with("Warnings only: screepy loads this file.\n"));
        let (broken, ok) = check_text("~/c.toml", Some("[gif]\nfps = \"fast\"\n"));
        assert!(!ok);
        assert!(broken.ends_with("screepy does not load this file until the errors are fixed.\n"));
        let (keys, ok) = check_text("~/c.toml", Some("[keys]\nopen = \"shift+1\"\n"));
        assert!(ok);
        assert!(keys.contains("line 2: ignoring keys.open = \"shift+1\""));
    }

    #[test]
    fn the_template_is_written_once() {
        let dir = std::env::temp_dir().join(format!("screepy-cfgfile-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("screepy").join("config.toml");
        assert!(check_file(&path).unwrap().1);
        assert!(ensure(&path, "Screenshots", "Screen Recordings").unwrap());
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("[keys]"));
        std::fs::write(&path, "appearance = \"dark\"\n").unwrap();
        assert!(!ensure(&path, "Screenshots", "Screen Recordings").unwrap());
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "appearance = \"dark\"\n"
        );
        assert!(stamp(&path).is_some());
        assert!(stamp(&dir.join("missing")).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn visual_wins_then_editor_then_nothing() {
        assert_eq!(
            editor(Some("code --wait"), Some("vim")),
            Some("code --wait".into())
        );
        assert_eq!(editor(Some("  "), Some(" vim ")), Some("vim".into()));
        assert_eq!(editor(None, Some("nano")), Some("nano".into()));
        assert_eq!(editor(None, Some("")), None);
        assert_eq!(editor(None, None), None);
    }

    #[test]
    fn the_editor_runs_through_the_shell_with_the_file_as_one_argument() {
        use std::ffi::OsStr;
        let file = Path::new("/Users/a/Library/Application Support/screepy/config.toml");
        let cmd = editor_command("code --wait", file);
        assert_eq!(cmd.get_program(), "sh");
        let args: Vec<&OsStr> = cmd.get_args().collect();
        assert_eq!(
            args,
            [
                OsStr::new("-c"),
                OsStr::new("code --wait \"$1\""),
                OsStr::new("sh"),
                file.as_os_str()
            ]
        );
    }
}
