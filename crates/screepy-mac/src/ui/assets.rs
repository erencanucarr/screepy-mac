use std::borrow::Cow;

use gpui::{AssetSource, Result, SharedString};

macro_rules! icons {
    ($($name:literal),* $(,)?) => {
        const ICONS: &[(&str, &[u8])] = &[
            $((
                concat!("icons/", $name, ".svg"),
                include_bytes!(concat!("../../../../assets/icons/", $name, ".svg")),
            )),*
        ];
    };
}

icons!(
    "arrow",
    "audio",
    "blur",
    "camera",
    "check",
    "close",
    "copy",
    "ellipse",
    "folder",
    "gif",
    "highlighter",
    "history",
    "line",
    "mic",
    "mic-off",
    "more",
    "mute",
    "ocr",
    "open",
    "pen",
    "picker",
    "pin",
    "qr",
    "record",
    "rect",
    "redact",
    "redo",
    "region",
    "resize",
    "save",
    "screen",
    "scroll",
    "select",
    "step",
    "text",
    "timer",
    "trash",
    "undo",
    "window"
);

pub fn icon(name: &str) -> SharedString {
    format!("icons/{name}.svg").into()
}

pub fn has(name: &str) -> bool {
    let path = icon(name);
    ICONS.iter().any(|(p, _)| *p == path.as_ref())
}

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(ICONS
            .iter()
            .find(|(p, _)| *p == path)
            .map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(ICONS
            .iter()
            .filter(|(p, _)| p.starts_with(path))
            .map(|(p, _)| SharedString::from(*p))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use screepy_core::shot::{Kind, Mode};

    use super::*;

    #[test]
    fn the_capture_bar_icons_are_bundled() {
        for name in [Kind::Photo.icon(), "timer"] {
            assert!(has(name), "{name}");
        }
        for mode in Mode::ALL {
            assert!(has(mode.icon()), "{}", mode.icon());
        }
        for tool in screepy_core::editor::mark::Tool::ALL {
            assert!(has(tool.name()), "{}", tool.name());
        }
        for kind in Kind::ALL {
            assert!(has(kind.icon()), "{}", kind.icon());
        }
        for name in [
            "undo", "redo", "ocr", "pin", "save", "copy", "close", "check", "picker", "open",
            "folder", "trash", "history", "more",
        ] {
            assert!(has(name), "{name}");
        }
        assert!(!has("missing"));
        let found = Assets.load("icons/region.svg").unwrap().unwrap();
        assert!(found.starts_with(b"<svg"));
        assert!(Assets.load("icons/none.svg").unwrap().is_none());
        assert_eq!(Assets.list("icons/").unwrap().len(), ICONS.len());
    }
}
