const DETAIL_CHARS: usize = 240;

pub fn detail(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut cut: String = flat.chars().take(DETAIL_CHARS).collect();
    if flat.chars().count() > DETAIL_CHARS {
        cut.push('…');
    }
    cut
}

pub fn with_hint(detail: &str, hint: &str) -> String {
    if detail.is_empty() {
        hint.to_owned()
    } else {
        format!("{detail}\n{hint}")
    }
}

pub fn failure(error: &anyhow::Error) -> String {
    let text = format!("{error:#}");
    crate::log_error!("{text}");
    with_hint(&detail(&text), crate::i18n::t().log_hint)
}

pub fn headline(text: &str) -> &str {
    text.split(" · ").next().unwrap_or(text)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alerts {
    pub text: String,
    pub shown: bool,
}

pub fn alerts(authorization: isize, alert: isize, style: isize, centre: isize) -> Alerts {
    let hidden = |text: &str| Alerts {
        text: text.to_owned(),
        shown: false,
    };
    match authorization {
        0 => return hidden("not asked"),
        1 => return hidden("denied"),
        2 | 3 => {}
        other => return hidden(&format!("unknown (authorization {other})")),
    }
    let mut text = String::from(if authorization == 3 {
        "allowed provisionally"
    } else {
        "allowed"
    });
    let shown = alert == 2 && matches!(style, 1 | 2);
    text.push_str(match (alert, style) {
        (2, 1) => ", banners",
        (2, 2) => ", alerts",
        (2, _) => ", but the alert style is None, so nothing appears on screen",
        _ => ", but alerts are off, so nothing appears on screen",
    });
    if centre != 2 {
        text.push_str(", not kept in Notification Centre");
    }
    Alerts { text, shown }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detail_is_one_plain_line() {
        assert_eq!(detail("a\n  b <c> & d"), "a b <c> & d");
        assert_eq!(detail(""), "");
    }

    #[test]
    fn hint_follows_the_detail() {
        assert_eq!(
            with_hint("no display", "Details: screepy log"),
            "no display\nDetails: screepy log"
        );
        assert_eq!(
            with_hint("", "Details: screepy log"),
            "Details: screepy log"
        );
    }

    #[test]
    fn detail_is_cut() {
        let long = "é".repeat(DETAIL_CHARS + 10);
        let cut = detail(&long);
        assert_eq!(cut.chars().count(), DETAIL_CHARS + 1);
        assert!(cut.ends_with('…'));
    }

    #[test]
    fn headline_drops_the_card_hint() {
        assert_eq!(
            headline("Saved and copied · click to open"),
            "Saved and copied"
        );
        assert_eq!(headline("Copied"), "Copied");
    }

    #[test]
    fn notification_settings_say_whether_anything_appears() {
        let banners = alerts(2, 2, 1, 2);
        assert_eq!(banners.text, "allowed, banners");
        assert!(banners.shown);
        assert_eq!(alerts(2, 2, 2, 2).text, "allowed, alerts");
        let silent = alerts(2, 2, 0, 2);
        assert!(!silent.shown);
        assert!(silent.text.contains("alert style is None"));
        let off = alerts(2, 1, 1, 1);
        assert!(!off.shown);
        assert_eq!(
            off.text,
            "allowed, but alerts are off, so nothing appears on screen, not kept in \
Notification Centre"
        );
        assert_eq!(alerts(3, 2, 1, 2).text, "allowed provisionally, banners");
        assert_eq!(alerts(0, 0, 0, 0).text, "not asked");
        assert_eq!(alerts(1, 2, 1, 2).text, "denied");
        assert!(!alerts(1, 2, 1, 2).shown);
        assert_eq!(alerts(9, 2, 1, 2).text, "unknown (authorization 9)");
    }
}
