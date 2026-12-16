use std::borrow::Cow;

pub const INTER_REGULAR: &[u8] = include_bytes!("../../../assets/fonts/Inter-Regular.ttf");
pub const INTER_SEMIBOLD: &[u8] = include_bytes!("../../../assets/fonts/Inter-SemiBold.ttf");
pub const INTER_BOLD: &[u8] = include_bytes!("../../../assets/fonts/Inter-Bold.ttf");
pub const MONO_REGULAR: &[u8] = include_bytes!("../../../assets/fonts/JetBrainsMono-Regular.ttf");

pub const EDITOR: screepy_core::editor::draw::Fonts = screepy_core::editor::draw::Fonts {
    text: INTER_SEMIBOLD,
    digits: INTER_BOLD,
};

pub const FAMILY: &str = "Inter";
pub const MONO: &str = "JetBrains Mono";

pub fn all() -> Vec<Cow<'static, [u8]>> {
    [INTER_REGULAR, INTER_SEMIBOLD, INTER_BOLD, MONO_REGULAR]
        .into_iter()
        .map(Cow::Borrowed)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_embedded_files_are_truetype_fonts() {
        let fonts = all();
        assert_eq!(fonts.len(), 4);
        for font in fonts {
            assert_eq!(&font[..4], [0, 1, 0, 0], "TrueType outlines");
            assert!(font.len() > 100_000);
        }
    }

    #[test]
    fn the_theme_defaults_name_the_embedded_families() {
        let theme =
            screepy_core::theme::Theme::resolve(&screepy_core::config::Config::default(), true);
        assert_eq!(theme.family, FAMILY);
        assert_eq!(theme.mono, MONO);
    }
}
