use screepy_core::config::Keys;
use screepy_core::i18n::Strings;
use screepy_core::keys::{Shortcut, Slot};
use screepy_core::shot::Kind;

use crate::platform::host::MenuEntry;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuAction {
    Open,
    Screen,
    ScreenAll,
    Config,
    Permissions,
    UnpinAll,
    Stop,
    Quit,
    Scroll,
    Record,
    Gif,
    Text,
    Qr,
    Log,
    Login,
    Version,
    Shortcuts,
    History,
}

impl MenuAction {
    pub const ALL: [MenuAction; 18] = [
        MenuAction::Open,
        MenuAction::Screen,
        MenuAction::ScreenAll,
        MenuAction::Config,
        MenuAction::Permissions,
        MenuAction::UnpinAll,
        MenuAction::Stop,
        MenuAction::Quit,
        MenuAction::Scroll,
        MenuAction::Record,
        MenuAction::Gif,
        MenuAction::Text,
        MenuAction::Qr,
        MenuAction::Log,
        MenuAction::Login,
        MenuAction::Version,
        MenuAction::Shortcuts,
        MenuAction::History,
    ];

    pub fn id(self) -> u32 {
        match self {
            MenuAction::Open => 1,
            MenuAction::Screen => 2,
            MenuAction::ScreenAll => 3,
            MenuAction::Config => 4,
            MenuAction::Quit => 5,
            MenuAction::Permissions => 6,
            MenuAction::UnpinAll => 7,
            MenuAction::Stop => 8,
            MenuAction::Scroll => 9,
            MenuAction::Record => 10,
            MenuAction::Gif => 11,
            MenuAction::Text => 12,
            MenuAction::Qr => 13,
            MenuAction::Log => 14,
            MenuAction::Login => 15,
            MenuAction::Version => 16,
            MenuAction::Shortcuts => 17,
            MenuAction::History => 18,
        }
    }

    pub fn from_id(id: u32) -> Option<MenuAction> {
        Self::ALL.into_iter().find(|a| a.id() == id)
    }

    pub fn kind(self) -> Option<Kind> {
        match self {
            MenuAction::Open => Some(Kind::Photo),
            MenuAction::Scroll => Some(Kind::Scroll),
            MenuAction::Record => Some(Kind::Video),
            MenuAction::Gif => Some(Kind::Gif),
            MenuAction::Text => Some(Kind::Text),
            MenuAction::Qr => Some(Kind::Qr),
            _ => None,
        }
    }
}

fn key(keys: &Keys, slot: Slot) -> Option<Shortcut> {
    Shortcut::parse(keys.get(slot)).ok().flatten()
}

/// What runs and can be ended from the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Running {
    Nothing,
    Recording,
    Scrolling,
}

pub struct Shown<'a> {
    pub running: Running,
    pub offers: &'a dyn Fn(Kind) -> bool,
    pub login: bool,
    pub history: bool,
    pub version: &'a str,
}

pub fn entries(t: &Strings, keys: &Keys, shown: &Shown<'_>) -> Vec<MenuEntry> {
    let words = &t.mac;
    let item = |action: MenuAction, title: &str, key| MenuEntry::new(action.id(), title, key);
    let mut menu = match shown.running {
        Running::Nothing => Vec::new(),
        Running::Recording => vec![
            item(MenuAction::Stop, t.rec_stop, None),
            MenuEntry::separator(),
        ],
        Running::Scrolling => vec![
            item(MenuAction::Stop, t.tip("check"), None),
            MenuEntry::separator(),
        ],
    };
    menu.extend([
        item(MenuAction::Open, words.menu_open, key(keys, Slot::Open)),
        item(
            MenuAction::Screen,
            words.menu_screen,
            key(keys, Slot::Screen),
        ),
        item(MenuAction::ScreenAll, words.menu_screen_all, None),
        item(MenuAction::Scroll, words.menu_scroll, None),
    ]);
    for group in [
        [
            (MenuAction::Record, words.menu_record),
            (MenuAction::Gif, words.menu_gif),
        ],
        [
            (MenuAction::Text, words.menu_text),
            (MenuAction::Qr, words.menu_qr),
        ],
    ] {
        let offered: Vec<MenuEntry> = group
            .into_iter()
            .filter(|(action, _)| action.kind().is_some_and(shown.offers))
            .map(|(action, title)| {
                let shortcut = (action == MenuAction::Record)
                    .then(|| key(keys, Slot::Record))
                    .flatten();
                item(action, title, shortcut)
            })
            .collect();
        if !offered.is_empty() {
            menu.push(MenuEntry::separator());
            menu.extend(offered);
        }
    }
    menu.push(MenuEntry::separator());
    if shown.history {
        menu.push(item(
            MenuAction::History,
            words.menu_history,
            key(keys, Slot::History),
        ));
    }
    menu.extend([
        item(MenuAction::UnpinAll, t.menu.close_all, None),
        MenuEntry::separator(),
        item(MenuAction::Shortcuts, words.menu_shortcuts, None),
        item(MenuAction::Config, words.menu_config, None),
        item(MenuAction::Log, words.menu_log, None),
        item(MenuAction::Permissions, words.menu_permissions, None),
        item(MenuAction::Login, words.menu_login, None).checked(shown.login),
        MenuEntry::separator(),
        item(
            MenuAction::Version,
            &format!("Screepy {}", shown.version),
            None,
        )
        .disabled(),
        item(MenuAction::Quit, words.menu_quit, None),
    ]);
    menu
}

#[cfg(test)]
mod tests {
    use screepy_core::i18n::{EN, TR};

    use super::*;

    fn all(_: Kind) -> bool {
        true
    }

    fn idle<'a>(offers: &'a dyn Fn(Kind) -> bool) -> Shown<'a> {
        Shown {
            running: Running::Nothing,
            offers,
            login: false,
            history: true,
            version: "0.1.0",
        }
    }

    #[test]
    fn ids_are_stable_and_never_the_separator() {
        for action in MenuAction::ALL {
            assert_ne!(action.id(), MenuEntry::SEPARATOR);
            assert_eq!(MenuAction::from_id(action.id()), Some(action));
            assert!(action.id() < screepy_core::pins::model::Cmd::MENU_BASE);
        }
        let mut ids: Vec<u32> = MenuAction::ALL.iter().map(|a| a.id()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids, (1..=18).collect::<Vec<u32>>());
        assert_eq!(MenuAction::from_id(0), None);
        assert_eq!(MenuAction::from_id(99), None);
    }

    #[test]
    fn the_menu_lists_every_action_with_its_shortcut() {
        let keys = Keys::default();
        let menu = entries(&EN, &keys, &idle(&all));
        let ids: Vec<u32> = menu.iter().map(|e| e.id).collect();
        assert_eq!(
            ids,
            [
                1, 2, 3, 9, 0, 10, 11, 0, 12, 13, 0, 18, 7, 0, 17, 4, 14, 6, 15, 0, 16, 5
            ]
        );
        assert_eq!(menu[11].title, "Capture History");
        assert_eq!(
            menu[11].key.as_ref().map(Shortcut::symbols),
            Some("⌥⇧H".into())
        );
        assert_eq!(menu[0].title, "Capture Area or Window");
        assert_eq!(
            menu[0].key.as_ref().map(Shortcut::symbols),
            Some("⌥⇧1".into())
        );
        assert_eq!(
            menu[1].key.as_ref().map(Shortcut::symbols),
            Some("⌥⇧2".into())
        );
        assert_eq!(menu[2].key, None);
        assert_eq!(menu[5].key, None);
        let record = Keys {
            record: "cmd+shift+5".into(),
            ..Keys::default()
        };
        let menu = entries(&EN, &record, &idle(&all));
        assert_eq!(menu[5].title, "Record Video");
        assert_eq!(
            menu[5].key.as_ref().map(Shortcut::symbols),
            Some("⇧⌘5".into())
        );
        assert_eq!(menu[14].title, "Keyboard Shortcuts…");
        let off = Keys {
            open: String::new(),
            ..Keys::default()
        };
        let turkish = entries(&TR, &off, &idle(&all));
        assert_eq!(turkish[0].key, None);
        assert_eq!(turkish.last().unwrap().title, "Screepy'den Çık");
        assert_eq!(turkish[3].title, "Kaydırmalı Yakalama");
        assert_eq!(turkish[11].title, "Yakalama Geçmişi");
    }

    #[test]
    fn the_history_row_leaves_when_the_history_is_off() {
        let keys = Keys::default();
        let off = entries(
            &EN,
            &keys,
            &Shown {
                history: false,
                ..idle(&all)
            },
        );
        assert!(off.iter().all(|e| e.id != MenuAction::History.id()));
        let ids: Vec<u32> = off.iter().map(|e| e.id).collect();
        assert_eq!(ids[9..13], [13, 0, 7, 0]);
    }

    #[test]
    fn every_capture_kind_has_a_row_unless_the_config_turns_it_off() {
        let keys = Keys::default();
        let full = entries(&EN, &keys, &idle(&all));
        for kind in [
            Kind::Photo,
            Kind::Scroll,
            Kind::Video,
            Kind::Gif,
            Kind::Text,
            Kind::Qr,
        ] {
            let rows = full
                .iter()
                .filter(|e| MenuAction::from_id(e.id).and_then(MenuAction::kind) == Some(kind))
                .count();
            assert_eq!(rows, 1, "{kind:?}");
        }
        let no_video = |kind: Kind| kind != Kind::Video;
        let ids: Vec<u32> = entries(&EN, &keys, &idle(&no_video))
            .iter()
            .map(|e| e.id)
            .collect();
        assert_eq!(ids[..8], [1, 2, 3, 9, 0, 11, 0, 12]);
        let photos_only = |kind: Kind| matches!(kind, Kind::Photo | Kind::Scroll);
        let ids: Vec<u32> = entries(&EN, &keys, &idle(&photos_only))
            .iter()
            .map(|e| e.id)
            .collect();
        assert_eq!(ids, [1, 2, 3, 9, 0, 18, 7, 0, 17, 4, 14, 6, 15, 0, 16, 5]);
    }

    #[test]
    fn start_at_login_is_ticked_and_the_version_cannot_be_picked() {
        let keys = Keys::default();
        let find = |menu: &[MenuEntry], action: MenuAction| {
            menu.iter().find(|e| e.id == action.id()).cloned().unwrap()
        };
        let off = entries(&EN, &keys, &idle(&all));
        assert!(!find(&off, MenuAction::Login).checked);
        assert_eq!(find(&off, MenuAction::Login).title, "Start at Login");
        let version = find(&off, MenuAction::Version);
        assert_eq!(version.title, "Screepy 0.1.0");
        assert!(!version.enabled);
        assert!(off.iter().filter(|e| !e.enabled).count() == 1);
        let on = entries(
            &TR,
            &keys,
            &Shown {
                login: true,
                ..idle(&all)
            },
        );
        assert!(find(&on, MenuAction::Login).checked);
        assert_eq!(find(&on, MenuAction::Login).title, "Girişte Başlat");
        assert_eq!(find(&on, MenuAction::Log).title, "Günlüğü Aç");
    }

    #[test]
    fn a_running_capture_can_be_ended_from_the_top_of_the_menu() {
        let keys = Keys::default();
        let recording = entries(
            &EN,
            &keys,
            &Shown {
                running: Running::Recording,
                ..idle(&all)
            },
        );
        assert_eq!(recording[0].id, MenuAction::Stop.id());
        assert_eq!(recording[0].title, EN.rec_stop);
        assert_eq!(recording[1].id, MenuEntry::SEPARATOR);
        assert_eq!(recording.len(), 24);
        let scrolling = entries(
            &TR,
            &keys,
            &Shown {
                running: Running::Scrolling,
                ..idle(&all)
            },
        );
        assert_eq!(scrolling[0].title, TR.tip("check"));
        assert_eq!(scrolling[2].id, MenuAction::Open.id());
    }
}
