pub mod assets;
pub mod card;
pub mod editor;
pub mod history;
pub mod overlay;
pub mod panel;
pub mod permission;
pub mod pin;
pub mod record;
pub mod scroll;
pub mod shortcuts;
pub mod style;
pub mod widgets;

/// The key a shortcut matches. Layouts that reach punctuation through Option (Turkish:
/// `[` is Option-8, `]` is Option-9) report the digit as the key and the punctuation as
/// `key_char`; the punctuation is what the shortcut means then.
pub fn shortcut_key(stroke: &gpui::Keystroke) -> &str {
    let m = stroke.modifiers;
    if m.alt
        && !m.platform
        && !m.control
        && let Some(c) = stroke.key_char.as_deref()
    {
        let mut chars = c.chars();
        if chars.next().is_some_and(|ch| ch.is_ascii_punctuation()) && chars.next().is_none() {
            return c;
        }
    }
    &stroke.key
}

pub fn application() -> gpui::Application {
    gpui_platform::application()
}

#[cfg(test)]
mod tests {
    use gpui::{Keystroke, Modifiers};

    use super::shortcut_key;

    fn stroke(key: &str, key_char: Option<&str>, alt: bool, command: bool) -> Keystroke {
        Keystroke {
            modifiers: Modifiers {
                alt,
                platform: command,
                ..Modifiers::default()
            },
            key: key.into(),
            key_char: key_char.map(Into::into),
        }
    }

    #[test]
    fn option_punctuation_counts_as_the_punctuation() {
        assert_eq!(shortcut_key(&stroke("9", Some("]"), true, false)), "]");
        assert_eq!(shortcut_key(&stroke("8", Some("["), true, false)), "[");
        assert_eq!(shortcut_key(&stroke("]", Some("]"), false, false)), "]");
        assert_eq!(shortcut_key(&stroke("e", Some("é"), true, false)), "e");
        assert_eq!(shortcut_key(&stroke("9", Some("]"), true, true)), "9");
    }
}
