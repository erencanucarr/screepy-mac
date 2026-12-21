use super::{Entry, Filter, Kind, THUMB_H, THUMB_W};
use crate::config::Position;
use crate::geom::Rect;
use crate::i18n::Strings;
use crate::theme::{Color, Theme};

pub const EDGE: f64 = 12.0;
pub const TOP_GAP: f64 = 8.0;
pub const MAX_W: f64 = 1320.0;
pub const MIN_W: f64 = 420.0;
pub const HEIGHT: f64 = 262.0;
pub const COLUMN_W: f64 = 280.0;
pub const COLUMN_MAX_H: f64 = 1100.0;
pub const COLUMN_MIN_H: f64 = 360.0;
pub const RADIUS: f64 = 18.0;
pub const PAD: f64 = 16.0;
pub const GAP: f64 = 14.0;
pub const CARD_W: f64 = THUMB_W;
pub const CARD_H: f64 = THUMB_H;
pub const ICON: f64 = 26.0;
pub const ICON_PIXELS: u32 = 64;
pub const STAGGER_MS: u32 = 28;
pub const STAGGER_MOST: usize = 10;
pub const RISE: f64 = 10.0;
pub const FADE_STEP_MS: u64 = 12;
pub const FROST: f32 = 0.9;
pub const FROST_LIGHT: f32 = 0.86;
pub const INK_LIGHT: f32 = 0.4;
pub const INK_DARK: f32 = 0.3;

pub fn frost(dark: bool) -> f32 {
    if dark { FROST } else { FROST_LIGHT }
}

pub fn ink(theme: &Theme, key: &str) -> Color {
    let colour = theme.c(key);
    let share = if theme.dark { INK_DARK } else { INK_LIGHT };
    colour.mix(theme.c("text").with_alpha(colour.a), share)
}

pub fn frame(visible: &Rect, position: Position) -> Rect {
    super::resize::frame(visible, position, None)
}

pub fn slide(position: Position, shown: f64) -> (f64, f64) {
    let away = RISE * (1.0 - shown.clamp(0.0, 1.0));
    match position {
        Position::Top => (0.0, -away),
        Position::Bottom => (0.0, away),
        Position::Left => (-away, 0.0),
        Position::Right => (away, 0.0),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    pub w: f64,
    pub h: f64,
    pub cover: bool,
}

pub const COVER_FROM: f64 = 0.84;
pub const SMALLEST: f64 = 0.42;

pub fn slot(pixels: (u32, u32), density: f64) -> Slot {
    let (pw, ph) = (f64::from(pixels.0), f64::from(pixels.1));
    if pw <= 0.0 || ph <= 0.0 {
        return Slot {
            w: CARD_W,
            h: CARD_H,
            cover: true,
        };
    }
    let fit = (CARD_W / pw).min(CARD_H / ph);
    let (w, h) = (pw * fit, ph * fit);
    if w >= CARD_W * COVER_FROM && h >= CARD_H * COVER_FROM {
        return Slot {
            w: CARD_W,
            h: CARD_H,
            cover: true,
        };
    }
    let natural = (pw / density.max(1.0) / w).clamp(SMALLEST, 1.0);
    Slot {
        w: (w * natural).round().max(1.0),
        h: (h * natural).round().max(1.0),
        cover: false,
    }
}

pub fn near(offset: f64, extent: f64, stride: f64, count: usize) -> std::ops::Range<usize> {
    let sound = stride > 0.0 && extent > 0.0 && offset.is_finite();
    if count == 0 || !sound {
        return 0..0;
    }
    let first = ((offset - extent) / stride).floor().max(0.0) as usize;
    let last = ((offset + 2.0 * extent) / stride).ceil().max(0.0) as usize;
    first.min(count)..last.min(count)
}

pub fn stagger(index: usize) -> u32 {
    STAGGER_MS * u32::try_from(index.min(STAGGER_MOST)).unwrap_or(0)
}

pub fn delayed(t: f64, delay: u32, run: u32) -> f64 {
    let total = f64::from(delay + run.max(1));
    ((t * total - f64::from(delay)) / f64::from(run.max(1))).clamp(0.0, 1.0)
}

pub fn fade(from: f64, to: f64, millis: u32) -> Vec<f64> {
    let steps = (u64::from(millis) / FADE_STEP_MS).max(1);
    (1..=steps)
        .map(|i| {
            let t = crate::ui::anim::out_cubic(i as f64 / steps as f64);
            crate::ui::anim::lerp(from, to, t)
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub entry: Entry,
    pub present: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    Restore(String),
    Copy(String),
    Open(String),
    Reveal(String),
    Remove(String),
    Clear,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Ignored,
    Changed,
    Close,
    Act(Act),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub command: bool,
    pub shift: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Model {
    items: Vec<Item>,
    filter: Filter,
    selected: Option<String>,
    upright: bool,
}

impl Model {
    pub fn new(items: Vec<Item>) -> Model {
        let mut model = Model {
            items,
            filter: Filter::All,
            selected: None,
            upright: false,
        };
        model.settle();
        model
    }

    pub fn upright(mut self, upright: bool) -> Model {
        self.upright = upright;
        self
    }

    pub fn is_upright(&self) -> bool {
        self.upright
    }

    pub fn filter(&self) -> Filter {
        self.filter
    }

    pub fn total(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn count(&self, filter: Filter) -> usize {
        self.items
            .iter()
            .filter(|i| filter.admits(i.entry.kind))
            .count()
    }

    pub fn visible(&self) -> Vec<&Item> {
        self.items
            .iter()
            .filter(|i| self.filter.admits(i.entry.kind))
            .collect()
    }

    pub fn ats(&self) -> impl Iterator<Item = i64> + '_ {
        self.items.iter().map(|i| i.entry.at)
    }

    pub fn item(&self, id: &str) -> Option<&Item> {
        self.items.iter().find(|i| i.entry.id == id)
    }

    pub fn selected(&self) -> Option<&str> {
        self.selected.as_deref()
    }

    pub fn selected_index(&self) -> Option<usize> {
        let id = self.selected.as_deref()?;
        self.visible().iter().position(|i| i.entry.id == id)
    }

    fn settle(&mut self) {
        if self.selected_index().is_none() {
            self.selected = self.visible().first().map(|i| i.entry.id.clone());
        }
    }

    pub fn select(&mut self, id: &str) -> bool {
        let shown = self.visible().iter().any(|i| i.entry.id == id);
        if !shown || self.selected.as_deref() == Some(id) {
            return false;
        }
        self.selected = Some(id.to_owned());
        true
    }

    fn select_at(&mut self, index: usize) -> bool {
        let id = self.visible().get(index).map(|i| i.entry.id.clone());
        match id {
            Some(id) => self.select(&id),
            None => false,
        }
    }

    pub fn step(&mut self, by: i64) -> bool {
        let len = self.visible().len();
        if len == 0 {
            return false;
        }
        let last = i64::try_from(len - 1).unwrap_or(0);
        let at = self
            .selected_index()
            .map_or(0, |i| i64::try_from(i).unwrap_or(0));
        self.select_at(usize::try_from((at + by).clamp(0, last)).unwrap_or(0))
    }

    fn cycle(&mut self, by: i64) -> bool {
        let len = i64::try_from(self.visible().len()).unwrap_or(0);
        if len == 0 {
            return false;
        }
        let at = self
            .selected_index()
            .map_or(0, |i| i64::try_from(i).unwrap_or(0));
        self.select_at(usize::try_from((at + by).rem_euclid(len)).unwrap_or(0))
    }

    pub fn set_filter(&mut self, filter: Filter) -> bool {
        if self.filter == filter {
            return false;
        }
        self.filter = filter;
        self.selected = self.visible().first().map(|i| i.entry.id.clone());
        true
    }

    pub fn remove(&mut self, id: &str) -> bool {
        let at = self.visible().iter().position(|i| i.entry.id == id);
        let before = self.items.len();
        self.items.retain(|i| i.entry.id != id);
        if self.items.len() == before {
            return false;
        }
        if self.selected.as_deref() == Some(id) {
            let shown = self.visible();
            let next = at.map(|i| i.min(shown.len().saturating_sub(1)));
            let heir = next.and_then(|i| shown.get(i)).map(|i| i.entry.id.clone());
            self.selected = heir;
        }
        self.settle();
        true
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.selected = None;
    }

    pub fn act(&self, id: &str, cmd: MenuCmd) -> Option<Act> {
        let item = self.item(id)?;
        let id = id.to_owned();
        match cmd {
            MenuCmd::Remove => Some(Act::Remove(id)),
            MenuCmd::Clear => Some(Act::Clear),
            MenuCmd::Resize => None,
            _ if !item.present => None,
            MenuCmd::Restore => Some(Act::Restore(id)),
            MenuCmd::Copy => Some(Act::Copy(id)),
            MenuCmd::Open => Some(Act::Open(id)),
            MenuCmd::Reveal => Some(Act::Reveal(id)),
        }
    }

    fn on_selected(&self, cmd: MenuCmd) -> Outcome {
        self.selected
            .as_deref()
            .and_then(|id| self.act(id, cmd))
            .map_or(Outcome::Ignored, Outcome::Act)
    }

    pub fn key(&mut self, key: &str, mods: Mods) -> Outcome {
        let changed = |moved: bool| {
            if moved {
                Outcome::Changed
            } else {
                Outcome::Ignored
            }
        };
        let key = match key {
            "up" if self.upright => "left",
            "down" if self.upright => "right",
            other => other,
        };
        if mods.command {
            let filter = match key {
                "1" => Some(Filter::All),
                "2" => Some(Filter::Screenshots),
                "3" => Some(Filter::Videos),
                "4" => Some(Filter::Gifs),
                _ => None,
            };
            if let Some(filter) = filter {
                return changed(self.set_filter(filter));
            }
            return match key {
                "c" => self.on_selected(MenuCmd::Copy),
                "o" => self.on_selected(MenuCmd::Open),
                "r" => self.on_selected(MenuCmd::Reveal),
                "backspace" | "delete" => self.on_selected(MenuCmd::Remove),
                "w" => Outcome::Close,
                "left" => changed(self.select_at(0)),
                "right" => changed(self.select_at(self.visible().len().saturating_sub(1))),
                _ => Outcome::Ignored,
            };
        }
        match key {
            "escape" => Outcome::Close,
            "left" => changed(self.step(-1)),
            "right" => changed(self.step(1)),
            "tab" => changed(self.cycle(if mods.shift { -1 } else { 1 })),
            "home" | "pageup" => changed(self.select_at(0)),
            "end" | "pagedown" => changed(self.select_at(self.visible().len().saturating_sub(1))),
            "enter" => self.on_selected(MenuCmd::Restore),
            "space" => self.on_selected(MenuCmd::Open),
            "backspace" | "delete" => self.on_selected(MenuCmd::Remove),
            _ => Outcome::Ignored,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuCmd {
    Restore,
    Copy,
    Open,
    Reveal,
    Remove,
    Clear,
    Resize,
}

impl MenuCmd {
    pub const MENU_BASE: u32 = 300;
    pub const ALL: [MenuCmd; 7] = [
        MenuCmd::Restore,
        MenuCmd::Copy,
        MenuCmd::Open,
        MenuCmd::Reveal,
        MenuCmd::Remove,
        MenuCmd::Clear,
        MenuCmd::Resize,
    ];

    pub fn id(self) -> u32 {
        Self::MENU_BASE
            + match self {
                MenuCmd::Restore => 1,
                MenuCmd::Copy => 2,
                MenuCmd::Open => 3,
                MenuCmd::Reveal => 4,
                MenuCmd::Remove => 5,
                MenuCmd::Clear => 6,
                MenuCmd::Resize => 7,
            }
    }

    pub fn from_id(id: u32) -> Option<MenuCmd> {
        Self::ALL.into_iter().find(|c| c.id() == id)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuItem {
    pub cmd: Option<MenuCmd>,
    pub title: &'static str,
    pub enabled: bool,
}

fn row(cmd: MenuCmd, title: &'static str, enabled: bool) -> MenuItem {
    MenuItem {
        cmd: Some(cmd),
        title,
        enabled,
    }
}

const RULE: MenuItem = MenuItem {
    cmd: None,
    title: "",
    enabled: true,
};

pub fn item_menu(item: &Item, t: &Strings) -> Vec<MenuItem> {
    let on = item.present;
    vec![
        row(MenuCmd::Restore, t.mac.hist_restore, on),
        RULE,
        row(MenuCmd::Copy, t.menu.copy, on),
        row(MenuCmd::Open, t.menu.open, on),
        row(MenuCmd::Reveal, t.menu.folder, on),
        RULE,
        row(MenuCmd::Remove, t.mac.hist_remove, true),
    ]
}

pub fn more_menu(empty: bool, t: &Strings) -> Vec<MenuItem> {
    vec![
        row(MenuCmd::Resize, t.mac.hist_resize, true),
        RULE,
        row(MenuCmd::Clear, t.mac.hist_clear, !empty),
    ]
}

pub fn meta(entry: &Entry) -> String {
    let size = if entry.kind == Kind::Scroll || !entry.kind.timed() {
        entry.size_text()
    } else {
        String::new()
    };
    let app = entry.app.as_ref().map_or("", |a| a.name.as_str());
    match (size.is_empty(), app.is_empty()) {
        (false, false) => format!("{size} · {app}"),
        (false, true) => size,
        (true, _) => app.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::App;
    use crate::i18n::{EN, TR};

    fn entry(id: &str, kind: Kind, at: i64) -> Entry {
        Entry {
            id: id.into(),
            kind,
            at,
            file: Some(format!("/p/{id}").into()),
            kept: None,
            thumb: None,
            still: None,
            width: 0,
            height: 0,
            bytes: 0,
            millis: 0,
            what: String::new(),
            word: None,
            dims: String::new(),
            app: None,
            screen: String::new(),
            area: None,
        }
    }

    fn item(id: &str, kind: Kind) -> Item {
        Item {
            entry: entry(id, kind, 0),
            present: true,
        }
    }

    fn model() -> Model {
        Model::new(vec![
            item("a", Kind::Photo),
            item("b", Kind::Video),
            item("c", Kind::Copy),
            item("d", Kind::Gif),
            item("e", Kind::Scroll),
        ])
    }

    fn ids(m: &Model) -> Vec<&str> {
        m.visible().iter().map(|i| i.entry.id.as_str()).collect()
    }

    fn over(top: Color, alpha: f32, under: Color) -> Color {
        under.mix(top.with_alpha(1.0), alpha).with_alpha(1.0)
    }

    fn luminance(c: Color) -> f64 {
        let linear = |v: f32| {
            let v = f64::from(v);
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
    }

    fn contrast(a: Color, b: Color) -> f64 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn small_text_on_a_light_panel_over_black_keeps_its_contrast() {
        let config = crate::config::Config::default();
        let light = Theme::resolve_with(&config, false, None);
        let black = Color::parse("#000000").unwrap();
        let panel = over(light.c("raised"), frost(false), black);
        assert_eq!(panel.hex(), "#D8D9DA");
        let hover = light.c("hover");
        let row = over(hover, hover.a, panel);
        let active = light.c("active");
        let pill = over(active, active.a, row);
        assert_eq!(ink(&light, "dim").hex(), "#434F5D");
        assert!(contrast(ink(&light, "dim"), panel) >= 4.5);
        assert!(contrast(ink(&light, "dim"), row) >= 4.5);
        assert!(contrast(ink(&light, "activeText"), pill) >= 4.5);
        assert!(contrast(ink(&light, "hot"), panel) >= 4.5);
        assert!(contrast(light.c("text"), panel) >= 7.0);
        assert!(contrast(light.c("dim"), panel) < 4.5);
    }

    #[test]
    fn small_text_on_a_dark_panel_over_white_keeps_its_contrast() {
        let config = crate::config::Config::default();
        let dark = Theme::resolve_with(&config, true, None);
        let white = Color::parse("#FFFFFF").unwrap();
        let panel = over(dark.c("raised"), frost(true), white);
        assert_eq!(panel.hex(), "#2F363F");
        assert_eq!(ink(&dark, "dim").hex(), "#A3ADBC");
        assert_eq!(ink(&dark, "hot").hex(), "#E1919A");
        let hover = dark.c("hover");
        let row = over(hover, hover.a, panel);
        let active = dark.c("active");
        let pill = over(active, active.a, row);
        assert!(contrast(ink(&dark, "dim"), panel) >= 4.5);
        assert!(contrast(ink(&dark, "dim"), row) >= 4.5);
        assert!(contrast(ink(&dark, "activeText"), pill) >= 4.5);
        assert!(contrast(ink(&dark, "hot"), panel) >= 4.5);
        assert!(contrast(dark.c("text"), panel) >= 7.0);
        assert!(contrast(dark.c("dim"), panel) < 4.5);
        let black = Color::parse("#000000").unwrap();
        assert_eq!(over(dark.c("raised"), frost(true), black).hex(), "#161D26");
    }

    const PLAIN: Mods = Mods {
        command: false,
        shift: false,
    };
    const CMD: Mods = Mods {
        command: true,
        shift: false,
    };
    const SHIFT: Mods = Mods {
        command: false,
        shift: true,
    };

    #[test]
    fn the_newest_capture_starts_selected() {
        let m = model();
        assert_eq!(m.selected(), Some("a"));
        assert_eq!(m.selected_index(), Some(0));
        assert_eq!(m.total(), 5);
        let empty = Model::new(Vec::new());
        assert_eq!(empty.selected(), None);
        assert!(empty.is_empty());
    }

    #[test]
    fn arrows_stop_at_the_ends_and_tab_wraps() {
        let mut m = model();
        assert_eq!(m.key("left", PLAIN), Outcome::Ignored);
        assert_eq!(m.key("right", PLAIN), Outcome::Changed);
        assert_eq!(m.selected(), Some("b"));
        assert_eq!(m.key("end", PLAIN), Outcome::Changed);
        assert_eq!(m.selected(), Some("e"));
        assert_eq!(m.key("right", PLAIN), Outcome::Ignored);
        assert_eq!(m.key("tab", PLAIN), Outcome::Changed);
        assert_eq!(m.selected(), Some("a"));
        assert_eq!(m.key("tab", SHIFT), Outcome::Changed);
        assert_eq!(m.selected(), Some("e"));
        assert_eq!(m.key("home", PLAIN), Outcome::Changed);
        assert_eq!(m.selected(), Some("a"));
        assert_eq!(m.key("right", CMD), Outcome::Changed);
        assert_eq!(m.selected(), Some("e"));
        assert_eq!(m.key("left", CMD), Outcome::Changed);
        assert_eq!(m.selected(), Some("a"));
        assert_eq!(m.key("x", PLAIN), Outcome::Ignored);
        let mut one = Model::new(vec![item("a", Kind::Photo)]);
        assert_eq!(one.key("tab", PLAIN), Outcome::Ignored);
        let mut none = Model::new(Vec::new());
        assert_eq!(none.key("right", PLAIN), Outcome::Ignored);
        assert_eq!(none.key("tab", PLAIN), Outcome::Ignored);
        assert_eq!(none.key("enter", PLAIN), Outcome::Ignored);
    }

    #[test]
    fn command_digits_switch_the_filter_and_select_the_first_card() {
        let mut m = model();
        m.select("c");
        assert_eq!(m.key("2", CMD), Outcome::Changed);
        assert_eq!(m.filter(), Filter::Screenshots);
        assert_eq!(ids(&m), ["a", "c", "e"]);
        assert_eq!(m.selected(), Some("a"));
        assert_eq!(m.key("2", CMD), Outcome::Ignored);
        assert_eq!(m.key("3", CMD), Outcome::Changed);
        assert_eq!(ids(&m), ["b"]);
        assert_eq!(m.selected(), Some("b"));
        assert_eq!(m.key("4", CMD), Outcome::Changed);
        assert_eq!(m.selected(), Some("d"));
        assert_eq!(m.key("1", CMD), Outcome::Changed);
        assert_eq!(m.selected(), Some("a"));
        assert_eq!(m.key("1", PLAIN), Outcome::Ignored);
        assert_eq!(m.key("5", CMD), Outcome::Ignored);
        assert_eq!(
            Filter::ALL.map(|f| m.count(f)),
            [5, 3, 1, 1],
            "every filter knows its count"
        );
        let mut photos = Model::new(vec![item("a", Kind::Photo)]);
        assert_eq!(photos.key("3", CMD), Outcome::Changed);
        assert_eq!(photos.selected(), None);
        assert!(photos.visible().is_empty());
        assert_eq!(photos.key("enter", PLAIN), Outcome::Ignored);
        assert_eq!(photos.key("1", CMD), Outcome::Changed);
        assert_eq!(photos.selected(), Some("a"));
    }

    #[test]
    fn keys_act_on_the_selected_capture() {
        let mut m = model();
        m.select("b");
        let on = |act: fn(String) -> Act| Outcome::Act(act("b".into()));
        assert_eq!(m.key("enter", PLAIN), on(Act::Restore));
        assert_eq!(m.key("space", PLAIN), on(Act::Open));
        assert_eq!(m.key("c", CMD), on(Act::Copy));
        assert_eq!(m.key("o", CMD), on(Act::Open));
        assert_eq!(m.key("r", CMD), on(Act::Reveal));
        assert_eq!(m.key("backspace", PLAIN), on(Act::Remove));
        assert_eq!(m.key("delete", PLAIN), on(Act::Remove));
        assert_eq!(m.key("backspace", CMD), on(Act::Remove));
        assert_eq!(m.key("c", PLAIN), Outcome::Ignored);
        assert_eq!(m.key("escape", PLAIN), Outcome::Close);
        assert_eq!(m.key("w", CMD), Outcome::Close);
        assert_eq!(m.selected(), Some("b"), "keys that act do not move");
    }

    #[test]
    fn a_capture_whose_file_is_gone_can_only_be_removed() {
        let mut gone = item("a", Kind::Photo);
        gone.present = false;
        let mut m = Model::new(vec![gone.clone(), item("b", Kind::Photo)]);
        assert_eq!(m.key("enter", PLAIN), Outcome::Ignored);
        assert_eq!(m.key("c", CMD), Outcome::Ignored);
        assert_eq!(m.key("o", CMD), Outcome::Ignored);
        assert_eq!(m.key("r", CMD), Outcome::Ignored);
        assert_eq!(m.act("a", MenuCmd::Restore), None);
        assert_eq!(m.act("a", MenuCmd::Remove), Some(Act::Remove("a".into())));
        assert_eq!(m.act("zzz", MenuCmd::Remove), None);
        assert_eq!(
            m.key("delete", PLAIN),
            Outcome::Act(Act::Remove("a".into()))
        );
        let menu = item_menu(&gone, &EN);
        let enabled: Vec<bool> = menu.iter().map(|i| i.enabled).collect();
        assert_eq!(enabled, [false, true, false, false, false, true, true]);
    }

    #[test]
    fn removing_selects_the_neighbour() {
        let mut m = model();
        m.select("c");
        assert!(m.remove("c"));
        assert_eq!(m.selected(), Some("d"));
        assert!(m.remove("a"));
        assert_eq!(m.selected(), Some("d"), "another card going leaves it");
        m.select("e");
        assert!(m.remove("e"));
        assert_eq!(
            m.selected(),
            Some("d"),
            "the last one hands over to its left"
        );
        assert!(!m.remove("e"));
        assert!(m.remove("d"));
        assert_eq!(m.selected(), Some("b"));
        assert!(m.remove("b"));
        assert_eq!(m.selected(), None);
        assert!(m.is_empty());
        let mut filtered = model();
        filtered.set_filter(Filter::Screenshots);
        filtered.select("c");
        filtered.remove("c");
        assert_eq!(filtered.selected(), Some("e"));
        filtered.remove("e");
        assert_eq!(filtered.selected(), Some("a"));
        filtered.remove("a");
        assert_eq!(filtered.selected(), None);
        assert_eq!(filtered.total(), 2);
        filtered.clear();
        assert!(filtered.is_empty());
    }

    #[test]
    fn selecting_needs_a_visible_card() {
        let mut m = model();
        assert!(!m.select("a"));
        assert!(m.select("d"));
        assert!(!m.select("nope"));
        m.set_filter(Filter::Videos);
        assert!(!m.select("a"));
        assert_eq!(m.selected(), Some("b"));
    }

    #[test]
    fn menu_ids_are_stable_and_clear_of_the_other_menus() {
        let mut seen = Vec::new();
        for cmd in MenuCmd::ALL {
            assert_eq!(MenuCmd::from_id(cmd.id()), Some(cmd));
            assert!(crate::pins::model::Cmd::from_id(cmd.id()).is_none());
            assert!(cmd.id() > crate::pins::model::Cmd::Opacity(100).id());
            seen.push(cmd.id());
        }
        assert_eq!(seen, [301, 302, 303, 304, 305, 306, 307]);
        assert_eq!(MenuCmd::from_id(300), None);
        assert_eq!(MenuCmd::from_id(5), None);
    }

    #[test]
    fn menus_name_every_action_in_both_languages() {
        for t in [&EN, &TR] {
            let menu = item_menu(&item("a", Kind::Photo), t);
            let cmds: Vec<Option<MenuCmd>> = menu.iter().map(|i| i.cmd).collect();
            assert_eq!(
                cmds,
                [
                    Some(MenuCmd::Restore),
                    None,
                    Some(MenuCmd::Copy),
                    Some(MenuCmd::Open),
                    Some(MenuCmd::Reveal),
                    None,
                    Some(MenuCmd::Remove)
                ]
            );
            assert!(menu.iter().all(|i| i.cmd.is_none() != !i.title.is_empty()));
            assert!(menu.iter().all(|i| i.enabled));
            let more = more_menu(false, t);
            let cmds: Vec<Option<MenuCmd>> = more.iter().map(|i| i.cmd).collect();
            assert_eq!(cmds, [Some(MenuCmd::Resize), None, Some(MenuCmd::Clear)]);
            assert!(more[2].enabled && !more_menu(true, t)[2].enabled);
            assert!(more[0].enabled && more_menu(true, t)[0].enabled);
        }
        assert_eq!(item_menu(&item("a", Kind::Gif), &EN)[0].title, "Restore");
        assert_eq!(more_menu(false, &TR)[2].title, "Geçmişi Temizle");
        assert_eq!(more_menu(false, &EN)[0].title, "Resize Panel");
        assert_eq!(more_menu(false, &TR)[0].title, "Paneli Boyutlandır");
    }

    #[test]
    fn the_panel_sits_under_the_menu_bar_across_the_screen() {
        let frame = |visible: &Rect| frame(visible, Position::Top);
        let laptop = Rect::new(0.0, 25.0, 1512.0, 957.0);
        assert_eq!(frame(&laptop), Rect::new(96.0, 33.0, 1320.0, HEIGHT));
        let small = Rect::new(0.0, 25.0, 1280.0, 775.0);
        assert_eq!(frame(&small), Rect::new(12.0, 33.0, 1256.0, HEIGHT));
        let second = Rect::new(-1920.0, -200.0, 1920.0, 1080.0);
        let f = frame(&second);
        assert_eq!((f.x, f.y, f.w), (-1620.0, -192.0, 1320.0));
        let tiny = Rect::new(0.0, 0.0, 300.0, 200.0);
        let f = frame(&tiny);
        assert_eq!((f.x, f.w, f.h), (0.0, 300.0, 192.0));
        assert!(f.right() <= tiny.right());
    }

    #[test]
    fn the_bottom_strip_sits_above_the_dock() {
        let docked = Rect::new(0.0, 25.0, 1512.0, 887.0);
        let f = frame(&docked, Position::Bottom);
        assert_eq!(f, Rect::new(96.0, 642.0, 1320.0, HEIGHT));
        assert_eq!(f.bottom(), docked.bottom() - TOP_GAP);
        let top = frame(&docked, Position::Top);
        assert_eq!((f.x, f.w, f.h), (top.x, top.w, top.h));
        let second = Rect::new(-1920.0, -200.0, 1920.0, 1080.0);
        let f = frame(&second, Position::Bottom);
        assert_eq!((f.x, f.y, f.w), (-1620.0, 610.0, 1320.0));
        let tiny = Rect::new(0.0, 40.0, 300.0, 200.0);
        let f = frame(&tiny, Position::Bottom);
        assert_eq!((f.x, f.y, f.w, f.h), (0.0, 40.0, 300.0, 192.0));
    }

    #[test]
    fn a_column_runs_down_the_chosen_side() {
        let laptop = Rect::new(0.0, 25.0, 1512.0, 957.0);
        let left = frame(&laptop, Position::Left);
        assert_eq!(left, Rect::new(8.0, 37.0, COLUMN_W, 933.0));
        let right = frame(&laptop, Position::Right);
        assert_eq!(right, Rect::new(1224.0, 37.0, COLUMN_W, 933.0));
        assert_eq!(right.right(), laptop.right() - TOP_GAP);
        let dock_left = Rect::new(70.0, 25.0, 1442.0, 957.0);
        assert_eq!(frame(&dock_left, Position::Left).x, 78.0);
        let dock_right = Rect::new(0.0, 25.0, 1442.0, 957.0);
        assert_eq!(frame(&dock_right, Position::Right).right(), 1434.0);
        let tall = Rect::new(-1440.0, -300.0, 1440.0, 2560.0);
        let f = frame(&tall, Position::Right);
        assert_eq!((f.x, f.y, f.h), (-288.0, 430.0, COLUMN_MAX_H));
        let f = frame(&tall, Position::Left);
        assert_eq!((f.x, f.y, f.h), (-1432.0, 430.0, COLUMN_MAX_H));
        let tiny = Rect::new(0.0, 0.0, 200.0, 300.0);
        let f = frame(&tiny, Position::Left);
        assert_eq!((f.x, f.y, f.w, f.h), (8.0, 0.0, 192.0, 300.0));
        let f = frame(&tiny, Position::Right);
        assert_eq!((f.x, f.right()), (0.0, 192.0));
    }

    #[test]
    fn every_edge_keeps_the_panel_on_its_display() {
        let screens = [
            Rect::new(0.0, 25.0, 1512.0, 957.0),
            Rect::new(0.0, 25.0, 1470.0, 860.0),
            Rect::new(1512.0, -400.0, 2560.0, 1415.0),
            Rect::new(-1080.0, 0.0, 1080.0, 1920.0),
        ];
        for visible in &screens {
            for position in Position::ALL {
                let f = frame(visible, position);
                assert!(f.x >= visible.x && f.right() <= visible.right());
                assert!(f.y >= visible.y && f.bottom() <= visible.bottom());
                assert!(f.w > 0.0 && f.h > 0.0);
                assert_eq!(f.w > f.h, !position.upright(), "{visible:?} {position:?}");
            }
        }
    }

    #[test]
    fn the_panel_slides_in_from_its_edge() {
        assert_eq!(slide(Position::Top, 0.0), (0.0, -RISE));
        assert_eq!(slide(Position::Bottom, 0.0), (0.0, RISE));
        assert_eq!(slide(Position::Left, 0.0), (-RISE, 0.0));
        assert_eq!(slide(Position::Right, 0.0), (RISE, 0.0));
        assert_eq!(slide(Position::Left, 0.5), (-RISE / 2.0, 0.0));
        for position in Position::ALL {
            assert_eq!(slide(position, 1.0), (0.0, 0.0));
            assert_eq!(slide(position, 2.0), (0.0, 0.0));
        }
    }

    #[test]
    fn a_column_is_walked_with_up_and_down() {
        let mut m = model().upright(true);
        assert!(m.is_upright());
        assert_eq!(m.key("up", PLAIN), Outcome::Ignored);
        assert_eq!(m.key("down", PLAIN), Outcome::Changed);
        assert_eq!(m.selected(), Some("b"));
        assert_eq!(m.key("down", PLAIN), Outcome::Changed);
        assert_eq!(m.key("up", PLAIN), Outcome::Changed);
        assert_eq!(m.selected(), Some("b"));
        assert_eq!(m.key("right", PLAIN), Outcome::Changed);
        assert_eq!(m.key("left", PLAIN), Outcome::Changed);
        assert_eq!(m.selected(), Some("b"), "left and right still move");
        assert_eq!(m.key("down", CMD), Outcome::Changed);
        assert_eq!(m.selected(), Some("e"));
        assert_eq!(m.key("down", PLAIN), Outcome::Ignored);
        assert_eq!(m.key("up", CMD), Outcome::Changed);
        assert_eq!(m.selected(), Some("a"));
        assert_eq!(m.key("tab", SHIFT), Outcome::Changed);
        assert_eq!(m.selected(), Some("e"));
        assert_eq!(m.key("3", CMD), Outcome::Changed);
        assert_eq!(m.key("down", PLAIN), Outcome::Ignored);
        assert_eq!(m.selected(), Some("b"));
        let mut flat = model();
        assert!(!flat.is_upright());
        assert_eq!(flat.key("down", PLAIN), Outcome::Ignored);
        assert_eq!(flat.key("up", PLAIN), Outcome::Ignored);
        assert_eq!(flat.key("down", CMD), Outcome::Ignored);
        assert_eq!(flat.selected(), Some("a"));
        let mut none = Model::new(Vec::new()).upright(true);
        assert_eq!(none.key("down", PLAIN), Outcome::Ignored);
    }

    #[test]
    fn thumbnails_fill_the_card_or_sit_inside_it() {
        let full = Slot {
            w: CARD_W,
            h: CARD_H,
            cover: true,
        };
        assert_eq!(slot((416, 256), 2.0), full);
        assert_eq!(slot((410, 256), 2.0), full);
        assert_eq!(slot((394, 256), 2.0), full);
        assert_eq!(slot((416, 234), 2.0), full, "16:9 is cropped a little");
        assert_eq!(slot((0, 0), 2.0), full);
        let tall = slot((192, 256), 2.0);
        assert_eq!((tall.w, tall.h, tall.cover), (96.0, 128.0, false));
        let wide = slot((416, 130), 2.0);
        assert_eq!((wide.w, wide.h, wide.cover), (208.0, 65.0, false));
        let tiny = slot((80, 40), 2.0);
        assert_eq!((tiny.w, tiny.h, tiny.cover), (87.0, 44.0, false));
        let small = slot((240, 100), 2.0);
        assert_eq!((small.w, small.h), (120.0, 50.0), "shown at its own size");
    }

    #[test]
    fn the_cards_near_the_visible_ones_are_found_from_the_scroll_offset() {
        assert_eq!(near(0.0, 1320.0, 222.0, 40), 0..12);
        assert_eq!(near(0.0, 1320.0, 534.0, 40), 0..5);
        assert_eq!(near(0.0, 1320.0, 534.0, 3), 0..3);
        assert_eq!(near(5340.0, 1320.0, 534.0, 40), 7..15);
        assert_eq!(near(20_000.0, 1320.0, 534.0, 40), 34..40);
        assert_eq!(near(90_000.0, 1320.0, 534.0, 40), 40..40);
        assert_eq!(near(-50.0, 1100.0, 372.0, 40), 0..6);
        assert_eq!(near(0.0, 1320.0, 534.0, 0), 0..0);
        assert_eq!(near(0.0, 1320.0, 0.0, 40), 0..0);
        assert_eq!(near(f64::NAN, 1320.0, 534.0, 40), 0..0);
    }

    #[test]
    fn cards_come_in_one_after_another() {
        assert_eq!(stagger(0), 0);
        assert_eq!(stagger(3), 3 * STAGGER_MS);
        assert_eq!(stagger(50), 10 * STAGGER_MS);
        assert_eq!(delayed(0.0, 0, 160), 0.0);
        assert_eq!(delayed(1.0, 0, 160), 1.0);
        assert_eq!(delayed(0.5, 160, 160), 0.0);
        assert_eq!(delayed(0.75, 160, 160), 0.5);
        assert_eq!(delayed(1.0, 160, 160), 1.0);
        assert_eq!(delayed(0.5, 0, 0), 0.5);
    }

    #[test]
    fn the_window_fades_in_steps_that_end_exactly() {
        let up = fade(0.0, 1.0, 160);
        assert_eq!(up.len(), 13);
        assert_eq!(up.last(), Some(&1.0));
        assert!(up.windows(2).all(|w| w[1] > w[0]));
        assert!(up[0] > 0.0 && up[5] > 0.5);
        let down = fade(1.0, 0.0, 110);
        assert_eq!(down.last(), Some(&0.0));
        assert!(down.windows(2).all(|w| w[1] < w[0]));
        assert_eq!(fade(0.0, 1.0, 0), [1.0]);
    }

    #[test]
    fn the_second_line_names_size_and_application() {
        let mut e = entry("a", Kind::Photo, 0);
        assert_eq!(meta(&e), "");
        (e.width, e.height) = (1280, 720);
        assert_eq!(meta(&e), "1280 × 720");
        e.app = Some(App {
            bundle: "com.apple.Safari".into(),
            name: "Safari".into(),
        });
        assert_eq!(meta(&e), "1280 × 720 · Safari");
        e.kind = Kind::Video;
        assert_eq!(meta(&e), "Safari");
        e.app = Some(App {
            bundle: "x".into(),
            name: String::new(),
        });
        assert_eq!(meta(&e), "");
    }
}
