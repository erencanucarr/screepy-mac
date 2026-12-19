use crate::config::Keys;
use crate::keys::Shortcut;

pub const BINDINGS: [(&str, &str, &str); 5] = [
    ("option+shift+3", "record", "video recording"),
    ("option+shift+4", "gif", "GIF recording"),
    ("option+shift+5", "scroll", "scrolling screenshot"),
    ("option+shift+t", "text", "read text"),
    ("option+shift+q", "qr", "read a QR code"),
];

pub const BREW_BINARIES: [&str; 2] = ["/opt/homebrew/bin/screepy", "/usr/local/bin/screepy"];

const OWN: [(&str, &str); 4] = [
    ("open", "area, window or screen"),
    ("screen", "the screen under the pointer"),
    ("record", "video recording"),
    ("history", "the capture history"),
];

fn shown(text: &str) -> String {
    match Shortcut::parse(text) {
        Ok(Some(key)) => format!("{key} ({})", key.symbols()),
        Ok(None) => "off".to_owned(),
        Err(_) => format!("{text} (not a shortcut)"),
    }
}

pub fn skhd_key(shortcut: &Shortcut) -> String {
    let mut mods = Vec::new();
    for (on, word) in [
        (shortcut.control, "ctrl"),
        (shortcut.option, "alt"),
        (shortcut.shift, "shift"),
        (shortcut.command, "cmd"),
    ] {
        if on {
            mods.push(word);
        }
    }
    if mods.is_empty() {
        shortcut.key.clone()
    } else {
        format!("{} - {}", mods.join(" + "), shortcut.key)
    }
}

fn own_keys(keys: &Keys) -> String {
    let set = [
        shown(&keys.open),
        shown(&keys.screen),
        shown(&keys.record),
        shown(&keys.history),
    ];
    let width = set.iter().map(|s| s.chars().count()).max().unwrap_or(0);
    let mut out = String::new();
    for ((command, what), key) in OWN.iter().zip(&set) {
        let pad = " ".repeat(width - key.chars().count());
        out.push_str(&format!("  {key}{pad}   screepy {command:<7} {what}\n"));
    }
    out
}

fn skhd(exe: &str) -> String {
    let mut out = String::new();
    for (key, command, _) in BINDINGS {
        if let Ok(Some(parsed)) = Shortcut::parse(key) {
            out.push_str(&format!("  {} : {exe} {command}\n", skhd_key(&parsed)));
        }
    }
    out
}

fn table() -> String {
    let mut out = String::new();
    for (key, command, what) in BINDINGS {
        let symbols = Shortcut::parse(key)
            .ok()
            .flatten()
            .map(|k| k.symbols())
            .unwrap_or_default();
        out.push_str(&format!("  {symbols:<5} screepy {command:<7} {what}\n"));
    }
    out
}

pub fn text(keys: &Keys, exe: &str) -> String {
    format!(
        "Screepy registers its own global shortcuts, so nothing has to be bound for these:

{own}
Change them, or turn one off with an empty string, under [keys] in the config
(`screepy config`). The daemon picks the change up when the file is saved.

  [keys]
  open = \"{open}\"
  screen = \"{screen}\"
  record = \"{record}\"
  history = \"{history}\"

USING CMD+SHIFT+3, 4 AND 5

macOS answers these itself. Choose \"Keyboard shortcuts...\" in the menu bar item:
Screepy shows which of them macOS still answers, opens Keyboard settings, and
once they are off puts screen, open and record on them.
To do the same by hand:

  1. Open System Settings > Keyboard > Keyboard Shortcuts... > Screenshots.
  2. Untick \"Save picture of screen as a file\" (cmd+shift+3), \"Save picture of
     selected area as a file\" (cmd+shift+4) and \"Screenshot and recording
     options\" (cmd+shift+5). The \"Copy picture ...\" rows use ctrl as well and
     can stay.
  3. Set screen = \"cmd+shift+3\", open = \"cmd+shift+4\" and
     record = \"cmd+shift+5\" in [keys].

While one is still on, macOS answers first; Screepy says so in a notification.

THE OTHER COMMANDS

gif, scroll, text and qr have no shortcut of their own, and record has none
unless keys.record is set; the menu bar item lists them all. To put them on keys, let a launcher run the commands. Launchers do
not read your shell's PATH, so the examples use the full path of screepy.

  Suggested keys:
{table}
skhd (~/.config/skhd/skhdrc, then `skhd --reload`):

{skhd}
Raycast: put one script per command into a folder, add the folder under
Settings > Extensions > Script Commands, then record a hotkey for each command.

  #!/bin/bash
  # @raycast.schemaVersion 1
  # @raycast.title Screepy: record
  # @raycast.mode silent
  {exe} record

Shortcuts app: New Shortcut > add \"Run Shell Script\" > Shortcut Details (the i
button) > Add Keyboard Shortcut. The script is one line:

  {exe} record

All of these only talk to the daemon, so they need no permission of their own;
the Screen Recording permission stays with Screepy.
",
        own = own_keys(keys),
        open = keys.open,
        screen = keys.screen,
        record = keys.record,
        history = keys.history,
        table = table(),
        skhd = skhd(exe),
    )
}

pub fn binary(candidates: &[&str], exists: impl Fn(&str) -> bool, own: Option<&str>) -> String {
    candidates
        .iter()
        .find(|path| exists(path))
        .map(|path| (*path).to_owned())
        .or_else(|| own.map(str::to_owned))
        .unwrap_or_else(|| "screepy".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXE: &str = "/opt/homebrew/bin/screepy";

    #[test]
    fn lists_the_configured_shortcuts() {
        let out = text(&Keys::default(), EXE);
        assert!(out.contains("  option+shift+1 (⌥⇧1)   screepy open    area, window or screen\n"));
        assert!(
            out.contains("  option+shift+2 (⌥⇧2)   screepy screen  the screen under the pointer\n")
        );
        assert!(out.contains("  open = \"option+shift+1\"\n  screen = \"option+shift+2\"\n"));
        let custom = Keys {
            open: "cmd+shift+4".into(),
            screen: String::new(),
            record: String::new(),
            history: String::new(),
        };
        let out = text(&custom, EXE);
        assert!(out.contains("  shift+cmd+4 (⇧⌘4)   screepy open    area, window or screen\n"));
        let pad = " ".repeat("shift+cmd+4 (⇧⌘4)".chars().count() - "off".len());
        assert!(out.contains(&format!(
            "  off{pad}   screepy screen  the screen under the pointer\n"
        )));
        let broken = Keys {
            open: "shift".into(),
            ..Keys::default()
        };
        assert!(text(&broken, EXE).contains("  shift (not a shortcut)"));
    }

    #[test]
    fn explains_the_system_shortcuts() {
        let out = text(&Keys::default(), EXE);
        assert!(out.contains("System Settings > Keyboard > Keyboard Shortcuts... > Screenshots"));
        for key in ["cmd+shift+3", "cmd+shift+4", "cmd+shift+5"] {
            assert!(out.contains(key), "{key} is missing");
        }
    }

    #[test]
    fn launcher_examples_use_the_full_path() {
        let out = text(&Keys::default(), EXE);
        assert!(out.contains("  alt + shift - 3 : /opt/homebrew/bin/screepy record\n"));
        assert!(out.contains("  alt + shift - q : /opt/homebrew/bin/screepy qr\n"));
        assert!(out.contains("  ⌥⇧3   screepy record  video recording\n"));
        assert!(out.contains("  # @raycast.schemaVersion 1\n"));
        assert!(out.contains("  /opt/homebrew/bin/screepy record\n"));
        assert!(out.contains("add \"Run Shell Script\" > Shortcut Details"));
        assert_eq!(
            out.matches("  /opt/homebrew/bin/screepy record\n").count(),
            2
        );
        for (_, command, _) in BINDINGS {
            assert!(
                out.contains(&format!("{EXE} {command}")),
                "{command} is missing"
            );
        }
    }

    #[test]
    fn every_suggested_key_is_a_valid_shortcut_that_macos_does_not_own() {
        let own = Keys::default();
        for (key, _, _) in BINDINGS {
            let parsed = Shortcut::parse(key).unwrap().unwrap();
            assert!(!parsed.system_owned());
            assert_ne!(key, own.open);
            assert_ne!(key, own.screen);
            assert_ne!(key, own.history);
        }
    }

    #[test]
    fn skhd_spells_modifiers_its_own_way() {
        let key = Shortcut::parse("ctrl+option+shift+cmd+f5")
            .unwrap()
            .unwrap();
        assert_eq!(skhd_key(&key), "ctrl + alt + shift + cmd - f5");
        let bare = Shortcut::parse("f6").unwrap().unwrap();
        assert_eq!(skhd_key(&bare), "f6");
    }

    #[test]
    fn prefers_the_homebrew_link_then_the_own_path() {
        let linked = binary(
            &BREW_BINARIES,
            |p| p == BREW_BINARIES[1],
            Some("/x/screepy"),
        );
        assert_eq!(linked, "/usr/local/bin/screepy");
        assert_eq!(
            binary(&BREW_BINARIES, |_| false, Some("/x/screepy")),
            "/x/screepy"
        );
        assert_eq!(binary(&BREW_BINARIES, |_| false, None), "screepy");
    }
}
