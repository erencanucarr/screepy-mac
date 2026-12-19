use anyhow::{Result, bail};

use crate::config::Keys;
use crate::keys::{Shortcut, Slot};

pub const DOMAIN: &str = "com.apple.symbolichotkeys";
pub const LIST: &str = "AppleSymbolicHotKeys";

const CMD_SHIFT: u64 = 0x12_0000;
const MODIFIERS: u64 = 0x1E_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub id: u32,
    pub key: &'static str,
    pub slot: Slot,
    code: u64,
}

pub const ROWS: [Row; 3] = [
    Row {
        id: 28,
        key: "cmd+shift+3",
        slot: Slot::Screen,
        code: 20,
    },
    Row {
        id: 30,
        key: "cmd+shift+4",
        slot: Slot::Open,
        code: 21,
    },
    Row {
        id: 184,
        key: "cmd+shift+5",
        slot: Slot::Record,
        code: 23,
    },
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub enabled: bool,
    pub code: Option<u64>,
    pub modifiers: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    Mac,
    Free,
    Screepy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Mac,
    Free,
    Taken,
}

impl Row {
    pub fn shortcut(&self) -> Shortcut {
        Shortcut::parse(self.key).ok().flatten().unwrap_or_default()
    }

    pub fn mac_owns(&self, entry: Option<Entry>) -> bool {
        let Some(e) = entry else {
            return true;
        };
        e.enabled
            && e.code.is_none_or(|c| c == self.code)
            && e.modifiers.is_none_or(|m| m & MODIFIERS == CMD_SHIFT)
    }

    pub fn owner(&self, entry: Option<Entry>, keys: &Keys) -> Owner {
        if self.mac_owns(entry) {
            Owner::Mac
        } else if Shortcut::parse(keys.get(self.slot)).ok().flatten() == Some(self.shortcut()) {
            Owner::Screepy
        } else {
            Owner::Free
        }
    }
}

pub fn owners(entry: impl Fn(u32) -> Option<Entry>, keys: &Keys) -> [Owner; 3] {
    ROWS.map(|row| row.owner(entry(row.id), keys))
}

pub fn stage(owners: &[Owner]) -> Stage {
    if owners.contains(&Owner::Mac) {
        Stage::Mac
    } else if owners.iter().all(|o| *o == Owner::Screepy) {
        Stage::Taken
    } else {
        Stage::Free
    }
}

pub fn assignments() -> [(&'static str, &'static str); 3] {
    ROWS.map(|row| (row.slot.key().trim_start_matches("keys."), row.key))
}

fn names(line: &str, name: &str) -> bool {
    line.strip_prefix(name)
        .is_some_and(|rest| rest.trim_start().starts_with('='))
}

fn commented(line: &str, name: &str) -> bool {
    line.strip_prefix('#')
        .is_some_and(|rest| names(rest.trim_start(), name))
}

fn is_keys_header(line: &str) -> bool {
    line.strip_prefix("[keys]")
        .is_some_and(|rest| rest.trim().is_empty() || rest.trim_start().starts_with('#'))
}

pub fn write_keys(text: &str, pairs: &[(&str, &str)]) -> Result<String> {
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let header = match lines.iter().position(|l| is_keys_header(l.trim())) {
        Some(i) => i,
        None => {
            if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                lines.push(String::new());
            }
            lines.push("[keys]".to_owned());
            lines.len() - 1
        }
    };
    for (name, value) in pairs {
        let end = lines[header + 1..]
            .iter()
            .position(|l| l.trim_start().starts_with('['))
            .map_or(lines.len(), |i| header + 1 + i);
        let section = header + 1..end;
        let set = format!("{name} = \"{value}\"");
        let active = section.clone().find(|&i| names(lines[i].trim(), name));
        let quiet = section.clone().find(|&i| commented(lines[i].trim(), name));
        match active.or(quiet) {
            Some(i) => lines[i] = set,
            None => {
                let last = section
                    .rev()
                    .find(|&i| !lines[i].trim().is_empty())
                    .unwrap_or(header);
                lines.insert(last + 1, set);
            }
        }
    }
    let mut out = lines.join("\n");
    out.push('\n');
    let parsed: toml::Table = toml::from_str(&out)?;
    for (name, value) in pairs {
        if parsed
            .get("keys")
            .and_then(|k| k.get(*name))
            .and_then(toml::Value::as_str)
            != Some(*value)
        {
            bail!("keys.{name} could not be written to the config");
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on() -> Option<Entry> {
        Some(Entry {
            enabled: true,
            code: None,
            modifiers: Some(CMD_SHIFT),
        })
    }

    fn off() -> Option<Entry> {
        Some(Entry {
            enabled: false,
            ..Entry::default()
        })
    }

    fn taken() -> Keys {
        Keys {
            open: "cmd+shift+4".into(),
            screen: "shift+cmd+3".into(),
            record: "cmd+shift+5".into(),
            ..Keys::default()
        }
    }

    #[test]
    fn macos_owns_a_shortcut_it_never_saved_or_left_on() {
        let row = ROWS[0];
        assert!(row.mac_owns(None));
        assert!(row.mac_owns(on()));
        assert!(row.mac_owns(Some(Entry {
            code: Some(20),
            ..on().unwrap()
        })));
        assert!(!row.mac_owns(off()));
        let moved = Entry {
            enabled: true,
            code: Some(20),
            modifiers: Some(0x14_0000),
        };
        assert!(!row.mac_owns(Some(moved)));
        let other_key = Entry {
            enabled: true,
            code: Some(5),
            modifiers: Some(CMD_SHIFT),
        };
        assert!(!row.mac_owns(Some(other_key)));
    }

    #[test]
    fn stages_follow_the_owners() {
        let defaults = Keys::default();
        let all_on = owners(|_| on(), &defaults);
        assert_eq!(all_on, [Owner::Mac; 3]);
        assert_eq!(stage(&all_on), Stage::Mac);
        let all_off = owners(|_| off(), &defaults);
        assert_eq!(all_off, [Owner::Free; 3]);
        assert_eq!(stage(&all_off), Stage::Free);
        let one_on = owners(|id| if id == 184 { None } else { off() }, &defaults);
        assert_eq!(stage(&one_on), Stage::Mac);
        let ours = owners(|_| off(), &taken());
        assert_eq!(ours, [Owner::Screepy; 3]);
        assert_eq!(stage(&ours), Stage::Taken);
        let half = Keys {
            record: String::new(),
            ..taken()
        };
        assert_eq!(stage(&owners(|_| off(), &half)), Stage::Free);
        assert_eq!(owners(|_| on(), &taken()), [Owner::Mac; 3]);
    }

    #[test]
    fn assigns_area_screen_and_record() {
        assert_eq!(
            assignments(),
            [
                ("screen", "cmd+shift+3"),
                ("open", "cmd+shift+4"),
                ("record", "cmd+shift+5"),
            ]
        );
    }

    #[test]
    fn writes_over_the_commented_template_lines() {
        let text = "[scroll]\n# interval = 150\n\n[keys]\n# Global shortcut.\n# open = \"option+shift+1\"\n\n# screen = \"option+shift+2\"\n\n[theme]\n# accent = \"#fff\"\n";
        let out = write_keys(text, &assignments()).unwrap();
        assert_eq!(
            out,
            "[scroll]\n# interval = 150\n\n[keys]\n# Global shortcut.\nopen = \"cmd+shift+4\"\n\nscreen = \"cmd+shift+3\"\nrecord = \"cmd+shift+5\"\n\n[theme]\n# accent = \"#fff\"\n"
        );
    }

    #[test]
    fn replaces_set_values_and_keeps_similar_names() {
        let text = "[keys]\nopen = \"ctrl+1\" # mine\n# opener = 1\nscreen=\"\"\n";
        let out = write_keys(text, &[("open", "cmd+shift+4"), ("screen", "cmd+shift+3")]).unwrap();
        assert_eq!(
            out,
            "[keys]\nopen = \"cmd+shift+4\"\n# opener = 1\nscreen = \"cmd+shift+3\"\n"
        );
    }

    #[test]
    fn adds_the_section_when_it_is_missing() {
        let out = write_keys("[video]\naudio = true", &[("open", "cmd+shift+4")]).unwrap();
        assert_eq!(
            out,
            "[video]\naudio = true\n\n[keys]\nopen = \"cmd+shift+4\"\n"
        );
        let empty = write_keys("", &[("open", "cmd+shift+4")]).unwrap();
        assert_eq!(empty, "[keys]\nopen = \"cmd+shift+4\"\n");
    }

    #[test]
    fn refuses_what_it_cannot_write_safely() {
        assert!(write_keys("keys = { open = \"ctrl+1\" }\n", &[("open", "cmd+shift+4")]).is_err());
        assert!(write_keys("[keys\n", &[("open", "cmd+shift+4")]).is_err());
    }
}
