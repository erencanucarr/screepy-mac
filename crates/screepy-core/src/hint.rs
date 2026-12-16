use std::io::{ErrorKind, IsTerminal};
use std::path::Path;

use crate::ipc::{Command, Invocation};

pub const TIP: &str = "screepy: tip: use the global shortcut or the menu bar icon instead of a \
terminal. The shortcuts are under [keys] in the config; `screepy config` opens it.";

const MARKER: &str = "shortcut-tip-shown";

pub fn should_show(invocation: &Invocation, terminal: bool, seen: bool) -> bool {
    terminal
        && !seen
        && matches!(
            invocation,
            Invocation::Send(Command::Open { .. } | Command::Screen | Command::ScreenAll)
        )
}

pub fn seen(dir: &Path) -> bool {
    match std::fs::symlink_metadata(dir.join(MARKER)) {
        Ok(_) => true,
        Err(e) => e.kind() != ErrorKind::NotFound,
    }
}

pub fn mark(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join(MARKER))
        .map(drop)
}

pub fn maybe_show(invocation: &Invocation) {
    if !should_show(invocation, std::io::stderr().is_terminal(), false) {
        return;
    }
    let Some(dir) = crate::files::data_dir() else {
        return;
    };
    if seen(&dir) {
        return;
    }
    eprintln!("{TIP}");
    let _ = mark(&dir);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shot::Kind;

    fn send(cmd: Command) -> Invocation {
        Invocation::Send(cmd)
    }

    #[test]
    fn only_capture_commands_in_a_terminal_before_the_marker() {
        let open = || {
            send(Command::Open {
                kind: Kind::Photo,
                mode: None,
            })
        };
        assert!(should_show(&open(), true, false));
        assert!(!should_show(&open(), false, false));
        assert!(!should_show(&open(), true, true));
        assert!(should_show(&send(Command::Screen), true, false));
        assert!(should_show(&send(Command::ScreenAll), true, false));
        for cmd in [
            Command::Ping,
            Command::Quit,
            Command::Cancel,
            Command::Reload,
        ] {
            assert!(!should_show(&send(cmd), true, false));
        }
        assert!(!should_show(&Invocation::Daemon, true, false));
        assert!(!should_show(&Invocation::Help, true, false));
        assert!(TIP.contains("[keys]"));
    }

    #[test]
    fn marker_round_trip() {
        let base = std::env::temp_dir().join(format!("screepy-hint-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let dir = base.join("state").join("screepy");
        assert!(!seen(&dir));
        mark(&dir).unwrap();
        assert!(seen(&dir));
        mark(&dir).unwrap();
        assert!(seen(&dir));
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn unwritable_dir_fails_without_panicking() {
        let base = std::env::temp_dir().join(format!("screepy-hint-ro-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let blocker = base.join("file");
        std::fs::write(&blocker, b"").unwrap();
        let dir = blocker.join("screepy");
        assert!(mark(&dir).is_err());
        assert!(seen(&dir));
        std::fs::remove_dir_all(&base).unwrap();
    }
}
