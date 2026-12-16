use screepy_core::keys::Shortcut;

pub const CMD: u32 = 0x0100;
pub const SHIFT: u32 = 0x0200;
pub const OPTION: u32 = 0x0800;
pub const CONTROL: u32 = 0x1000;

const CODES: [(&str, u32); 52] = [
    ("a", 0x00),
    ("s", 0x01),
    ("d", 0x02),
    ("f", 0x03),
    ("h", 0x04),
    ("g", 0x05),
    ("z", 0x06),
    ("x", 0x07),
    ("c", 0x08),
    ("v", 0x09),
    ("b", 0x0B),
    ("q", 0x0C),
    ("w", 0x0D),
    ("e", 0x0E),
    ("r", 0x0F),
    ("y", 0x10),
    ("t", 0x11),
    ("1", 0x12),
    ("2", 0x13),
    ("3", 0x14),
    ("4", 0x15),
    ("6", 0x16),
    ("5", 0x17),
    ("9", 0x19),
    ("7", 0x1A),
    ("8", 0x1C),
    ("0", 0x1D),
    ("o", 0x1F),
    ("u", 0x20),
    ("i", 0x22),
    ("p", 0x23),
    ("return", 0x24),
    ("l", 0x25),
    ("j", 0x26),
    ("k", 0x28),
    ("n", 0x2D),
    ("m", 0x2E),
    ("tab", 0x30),
    ("space", 0x31),
    ("escape", 0x35),
    ("f5", 0x60),
    ("f6", 0x61),
    ("f7", 0x62),
    ("f3", 0x63),
    ("f8", 0x64),
    ("f9", 0x65),
    ("f11", 0x67),
    ("f10", 0x6D),
    ("f12", 0x6F),
    ("f4", 0x76),
    ("f2", 0x78),
    ("f1", 0x7A),
];

pub fn key_code(key: &str) -> Option<u32> {
    CODES.iter().find(|(name, _)| *name == key).map(|(_, c)| *c)
}

pub fn modifiers(shortcut: &Shortcut) -> u32 {
    let mut out = 0;
    for (on, bit) in [
        (shortcut.command, CMD),
        (shortcut.shift, SHIFT),
        (shortcut.option, OPTION),
        (shortcut.control, CONTROL),
    ] {
        if on {
            out |= bit;
        }
    }
    out
}

pub fn carbon(shortcut: &Shortcut) -> Option<(u32, u32)> {
    Some((key_code(&shortcut.key)?, modifiers(shortcut)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_name_has_its_own_code() {
        let names = screepy_core::keys::key_names();
        assert_eq!(names.len(), CODES.len());
        let mut seen = Vec::new();
        for name in names {
            let code = key_code(&name).unwrap_or_else(|| panic!("{name} has no key code"));
            assert!(!seen.contains(&code), "{name} shares its code");
            seen.push(code);
        }
        assert_eq!(key_code("ş"), None);
    }

    #[test]
    fn shortcuts_map_to_carbon_values() {
        let open = Shortcut::parse("option+shift+1").unwrap().unwrap();
        assert_eq!(carbon(&open), Some((0x12, OPTION | SHIFT)));
        let all = Shortcut::parse("ctrl+cmd+f6").unwrap().unwrap();
        assert_eq!(carbon(&all), Some((0x61, CONTROL | CMD)));
        assert_eq!(key_code("5"), Some(0x17));
        assert_eq!(key_code("6"), Some(0x16));
    }
}
