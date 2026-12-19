use std::fmt;

pub const LETTERS: &str = "abcdefghijklmnopqrstuvwxyz";
pub const DIGITS: &str = "0123456789";
pub const NAMED: [&str; 16] = [
    "f1", "f2", "f3", "f4", "f5", "f6", "f7", "f8", "f9", "f10", "f11", "f12", "space", "tab",
    "return", "escape",
];

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Shortcut {
    pub control: bool,
    pub option: bool,
    pub shift: bool,
    pub command: bool,
    pub key: String,
}

pub fn key_names() -> Vec<String> {
    LETTERS
        .chars()
        .chain(DIGITS.chars())
        .map(String::from)
        .chain(NAMED.iter().map(|n| (*n).to_owned()))
        .collect()
}

fn key_name(word: &str) -> Option<String> {
    let word = match word {
        "enter" => "return",
        "esc" => "escape",
        other => other,
    };
    let mut chars = word.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if LETTERS.contains(c) || DIGITS.contains(c) => Some(c.to_string()),
        _ => NAMED.contains(&word).then(|| word.to_owned()),
    }
}

impl Shortcut {
    pub fn parse(text: &str) -> Result<Option<Shortcut>, String> {
        let text = text.trim().to_lowercase();
        if text.is_empty() {
            return Ok(None);
        }
        let mut out = Shortcut::default();
        for word in text.split('+').map(str::trim) {
            match word {
                "ctrl" | "control" => out.control = true,
                "opt" | "option" | "alt" => out.option = true,
                "shift" => out.shift = true,
                "cmd" | "command" | "super" => out.command = true,
                "" => return Err("there is a + without a key next to it".into()),
                other if !out.key.is_empty() => {
                    return Err(format!("it names two keys, {} and {other}", out.key));
                }
                other => {
                    out.key = key_name(other).ok_or_else(|| format!("{other} is not a key"))?;
                }
            }
        }
        if out.key.is_empty() {
            return Err("it has no key, only modifiers".into());
        }
        let function = out.key.len() > 1 && out.key.starts_with('f');
        if !(out.control || out.option || out.command || function) {
            return Err(
                "it needs ctrl, option or cmd, or it would take the key from typing".into(),
            );
        }
        Ok(Some(out))
    }

    pub fn system_owned(&self) -> bool {
        self.command && self.shift && !self.option && matches!(self.key.as_str(), "3" | "4" | "5")
    }

    pub fn symbols(&self) -> String {
        let mut out = String::new();
        for (on, glyph) in [
            (self.control, "⌃"),
            (self.option, "⌥"),
            (self.shift, "⇧"),
            (self.command, "⌘"),
        ] {
            if on {
                out.push_str(glyph);
            }
        }
        match self.key.as_str() {
            "space" => out.push_str("Space"),
            "tab" => out.push('⇥'),
            "return" => out.push('↩'),
            "escape" => out.push('⎋'),
            key => out.push_str(&key.to_uppercase()),
        }
        out
    }
}

impl fmt::Display for Shortcut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (on, word) in [
            (self.control, "ctrl"),
            (self.option, "option"),
            (self.shift, "shift"),
            (self.command, "cmd"),
        ] {
            if on {
                write!(f, "{word}+")?;
            }
        }
        f.write_str(&self.key)
    }
}

pub fn problem(text: &str) -> Option<String> {
    Shortcut::parse(text).err()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Slot {
    Open,
    Screen,
    Record,
    History,
}

impl Slot {
    pub const ALL: [Slot; 4] = [Slot::Open, Slot::Screen, Slot::Record, Slot::History];

    pub fn id(self) -> u32 {
        match self {
            Slot::Open => 1,
            Slot::Screen => 2,
            Slot::Record => 3,
            Slot::History => 4,
        }
    }

    pub fn from_id(id: u32) -> Option<Slot> {
        Slot::ALL.into_iter().find(|s| s.id() == id)
    }

    pub fn key(self) -> &'static str {
        match self {
            Slot::Open => "keys.open",
            Slot::Screen => "keys.screen",
            Slot::Record => "keys.record",
            Slot::History => "keys.history",
        }
    }
}

pub fn clashes(shortcuts: &[(Slot, Shortcut)]) -> Vec<(Slot, Slot)> {
    let mut out = Vec::new();
    for (i, (a, first)) in shortcuts.iter().enumerate() {
        for (b, second) in &shortcuts[i + 1..] {
            if first == second {
                out.push((*a, *b));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(text: &str) -> Shortcut {
        Shortcut::parse(text).unwrap().unwrap()
    }

    #[test]
    fn parses_modifiers_in_any_order_and_spelling() {
        let s = parsed("Option + Shift+1");
        assert_eq!(
            s,
            Shortcut {
                option: true,
                shift: true,
                key: "1".into(),
                ..Shortcut::default()
            }
        );
        assert_eq!(s.to_string(), "option+shift+1");
        assert_eq!(s.symbols(), "⌥⇧1");
        assert_eq!(parsed("cmd+ctrl+alt+S").to_string(), "ctrl+option+cmd+s");
        assert_eq!(parsed("control+command+enter").symbols(), "⌃⌘↩");
        assert_eq!(parsed("f6").to_string(), "f6");
        assert_eq!(parsed("shift+F12").symbols(), "⇧F12");
        assert_eq!(parsed("opt+space").symbols(), "⌥Space");
        assert_eq!(Shortcut::parse("  "), Ok(None));
        assert_eq!(
            parsed(&parsed("super+esc").to_string()),
            parsed("cmd+escape")
        );
    }

    #[test]
    fn rejects_what_cannot_be_registered() {
        for (text, why) in [
            ("shift+1", "needs ctrl, option or cmd"),
            ("a", "needs ctrl, option or cmd"),
            ("ctrl+shift", "no key"),
            ("ctrl+a+b", "two keys, a and b"),
            ("ctrl++a", "without a key"),
            ("ctrl+ş", "ş is not a key"),
            ("ctrl+f13", "f13 is not a key"),
            ("hyper+a", "hyper is not a key"),
        ] {
            let err = problem(text).unwrap_or_else(|| panic!("{text} was accepted"));
            assert!(err.contains(why), "{text}: {err}");
        }
        assert_eq!(problem("ctrl+a"), None);
        assert_eq!(problem(""), None);
    }

    #[test]
    fn knows_the_system_screenshot_shortcuts() {
        assert!(parsed("cmd+shift+4").system_owned());
        assert!(parsed("cmd+shift+ctrl+3").system_owned());
        assert!(!parsed("option+shift+4").system_owned());
        assert!(!parsed("cmd+shift+6").system_owned());
    }

    #[test]
    fn key_names_parse_back() {
        let names = key_names();
        assert_eq!(names.len(), 26 + 10 + NAMED.len());
        for name in names {
            assert_eq!(parsed(&format!("ctrl+{name}")).key, name);
        }
    }

    #[test]
    fn slots_have_stable_ids_and_report_clashes() {
        for slot in Slot::ALL {
            assert_eq!(Slot::from_id(slot.id()), Some(slot));
        }
        assert_eq!(Slot::from_id(0), None);
        let same = [
            (Slot::Open, parsed("ctrl+1")),
            (Slot::Screen, parsed("control+1")),
        ];
        assert_eq!(clashes(&same), [(Slot::Open, Slot::Screen)]);
        let apart = [
            (Slot::Open, parsed("ctrl+1")),
            (Slot::Screen, parsed("ctrl+2")),
        ];
        assert!(clashes(&apart).is_empty());
    }
}
