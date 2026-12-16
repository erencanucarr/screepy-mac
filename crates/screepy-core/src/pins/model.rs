use crate::geom::{Point, Rect};
use crate::i18n::Menu;

use super::place::{self, MAX_SCALE, MIN_SCALE, Placement};

pub const CORNER: f64 = 18.0;
pub const BADGE: f64 = 34.0;
pub const BADGE_MIN: (f64, f64) = (80.0, 50.0);
pub const OPACITIES: [u32; 4] = [100, 75, 50, 25];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmd {
    Copy,
    SaveAs,
    Open,
    Reveal,
    Opacity(u32),
    Through,
    Close,
    CloseAll,
}

impl Cmd {
    pub const MENU_BASE: u32 = 100;

    pub fn id(self) -> u32 {
        Self::MENU_BASE
            + match self {
                Cmd::Copy => 1,
                Cmd::SaveAs => 2,
                Cmd::Open => 3,
                Cmd::Reveal => 4,
                Cmd::Through => 5,
                Cmd::Close => 6,
                Cmd::CloseAll => 7,
                Cmd::Opacity(percent) => 10 + percent,
            }
    }

    pub fn from_id(id: u32) -> Option<Cmd> {
        let fixed = [
            Cmd::Copy,
            Cmd::SaveAs,
            Cmd::Open,
            Cmd::Reveal,
            Cmd::Through,
            Cmd::Close,
            Cmd::CloseAll,
        ];
        fixed
            .into_iter()
            .chain(OPACITIES.into_iter().map(Cmd::Opacity))
            .find(|cmd| cmd.id() == id)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub cmd: Option<Cmd>,
    pub title: String,
    pub checked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    None,
    Changed,
    Run(Cmd),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pin {
    base: (f64, f64),
    screen: Rect,
    place: Placement,
    opacity: f64,
    through: bool,
}

impl Pin {
    pub fn new(pixels: (u32, u32), scale: f64, screen: Rect, area: Option<Rect>) -> Pin {
        let k = scale.max(1.0);
        let base = (
            (f64::from(pixels.0) / k).max(1.0),
            (f64::from(pixels.1) / k).max(1.0),
        );
        let local = area.map(|a| a.translate(-screen.x, -screen.y));
        let place = place::place(local, base.0, base.1, screen.w, screen.h);
        Pin {
            base,
            screen,
            place,
            opacity: 1.0,
            through: false,
        }
    }

    pub fn rect(&self) -> Rect {
        Rect::new(
            self.screen.x + self.place.x,
            self.screen.y + self.place.y,
            (self.base.0 * self.place.s).max(1.0),
            (self.base.1 * self.place.s).max(1.0),
        )
    }

    pub fn scale(&self) -> f64 {
        self.place.s
    }

    pub fn opacity(&self) -> f64 {
        self.opacity
    }

    pub fn through(&self) -> bool {
        self.through
    }

    pub fn shown_opacity(&self) -> f64 {
        self.opacity * if self.through { 0.85 } else { 1.0 }
    }

    pub fn moved_to(&mut self, x: f64, y: f64) {
        self.place.x = x - self.screen.x;
        self.place.y = y - self.screen.y;
    }

    pub fn zoom(&mut self, factor: f64, at: Point) {
        self.place = place::zoom(self.place, factor, at.x, at.y);
    }

    pub fn zoom_centre(&mut self, factor: f64) {
        let r = self.rect();
        self.zoom(factor, Point::new(r.w / 2.0, r.h / 2.0));
    }

    pub fn resize_to(&mut self, width: f64) {
        self.place.s = (width / self.base.0).clamp(MIN_SCALE, MAX_SCALE);
    }

    pub fn fade(&mut self, delta: f64) {
        self.opacity = place::fade(self.opacity, delta);
    }

    pub fn set_opacity(&mut self, percent: u32) {
        self.opacity = place::fade(f64::from(percent) / 100.0, 0.0);
    }

    pub fn set_through(&mut self, on: bool) {
        self.through = on;
    }

    pub fn has_badge(&self) -> bool {
        let r = self.rect();
        self.through || (r.w > BADGE_MIN.0 && r.h > BADGE_MIN.1)
    }

    pub fn badge(&self) -> Rect {
        let r = self.rect();
        let side = BADGE.min(r.w).min(r.h);
        Rect::new(r.right() - side, r.y, side, side)
    }

    pub fn on_corner(&self, local: Point) -> bool {
        let r = self.rect();
        local.x >= r.w - CORNER && local.y >= r.h - CORNER
    }

    pub fn catches(&self, pointer: Option<Point>) -> bool {
        !self.through || pointer.is_some_and(|p| self.badge().contains(p))
    }

    pub fn key(&mut self, key: &str, command: bool) -> Act {
        match (key, command) {
            ("escape", _) => Act::Run(Cmd::Close),
            ("c", true) => Act::Run(Cmd::Copy),
            ("s", true) => Act::Run(Cmd::SaveAs),
            ("o", false) => Act::Run(Cmd::Open),
            ("t", false) => Act::Run(Cmd::Through),
            ("+" | "=", _) => {
                self.zoom_centre(1.1);
                Act::Changed
            }
            ("-", _) => {
                self.zoom_centre(1.0 / 1.1);
                Act::Changed
            }
            ("0", _) => {
                self.zoom_centre(1.0 / self.place.s);
                Act::Changed
            }
            ("[", _) => {
                self.fade(-0.1);
                Act::Changed
            }
            ("]", _) => {
                self.fade(0.1);
                Act::Changed
            }
            _ => Act::None,
        }
    }

    pub fn menu(&self, m: &Menu, others: bool) -> Vec<Entry> {
        let item = |cmd: Cmd, title: &str, checked: bool| Entry {
            cmd: Some(cmd),
            title: title.to_owned(),
            checked,
        };
        let line = || Entry {
            cmd: None,
            title: String::new(),
            checked: false,
        };
        let now = (self.opacity * 100.0).round() as u32;
        let mut out = vec![
            item(Cmd::Copy, m.copy, false),
            item(Cmd::SaveAs, m.save_as, false),
            item(Cmd::Open, m.open, false),
            item(Cmd::Reveal, m.folder, false),
            line(),
        ];
        for percent in OPACITIES {
            let title = format!("{} {percent}%", m.opacity);
            out.push(item(Cmd::Opacity(percent), &title, now == percent));
        }
        out.push(line());
        out.push(item(Cmd::Through, m.through, self.through));
        out.push(line());
        out.push(item(Cmd::Close, m.close, false));
        if others {
            out.push(item(Cmd::CloseAll, m.close_all, false));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::EN;

    fn screen() -> Rect {
        Rect::new(1440.0, 0.0, 1920.0, 1080.0)
    }

    fn pin() -> Pin {
        let area = Rect::new(1540.0, 200.0, 400.0, 300.0);
        Pin::new((800, 600), 2.0, screen(), Some(area))
    }

    #[test]
    fn a_fresh_capture_is_pinned_where_it_was_taken() {
        assert_eq!(pin().rect(), Rect::new(1540.0, 200.0, 400.0, 300.0));
        let loose = Pin::new((800, 600), 2.0, screen(), None);
        assert_eq!(loose.rect(), Rect::new(1440.0 + 760.0, 390.0, 400.0, 300.0));
        assert_eq!(loose.scale(), 1.0);
    }

    #[test]
    fn zooming_keeps_the_point_under_the_pointer() {
        let mut p = pin();
        p.zoom(2.0, Point::new(100.0, 60.0));
        assert_eq!(p.rect(), Rect::new(1440.0, 140.0, 800.0, 600.0));
        p.zoom(100.0, Point::new(0.0, 0.0));
        assert_eq!(p.scale(), MAX_SCALE);
        p.key("0", false);
        assert!((p.scale() - 1.0).abs() < 1e-9);
        assert_eq!(p.key("-", false), Act::Changed);
        assert!(p.scale() < 1.0);
    }

    #[test]
    fn the_corner_resizes_and_moves_are_kept() {
        let mut p = pin();
        assert!(p.on_corner(Point::new(395.0, 295.0)));
        assert!(!p.on_corner(Point::new(395.0, 100.0)));
        p.resize_to(200.0);
        assert_eq!(p.rect(), Rect::new(1540.0, 200.0, 200.0, 150.0));
        p.resize_to(1.0);
        assert_eq!(p.scale(), MIN_SCALE);
        p.moved_to(1500.0, 20.0);
        assert_eq!(p.rect().x, 1500.0);
        assert_eq!(p.rect().y, 20.0);
    }

    #[test]
    fn opacity_steps_and_stays_readable() {
        let mut p = pin();
        for _ in 0..20 {
            p.key("[", false);
        }
        assert_eq!(p.opacity(), place::MIN_OPACITY);
        p.set_opacity(75);
        assert_eq!(p.opacity(), 0.75);
        assert_eq!(p.key("]", false), Act::Changed);
        assert_eq!(p.opacity(), 0.85);
    }

    #[test]
    fn a_click_through_pin_only_catches_its_badge() {
        let mut p = pin();
        assert!(p.catches(None));
        p.set_through(true);
        assert!(!p.catches(None));
        assert!(!p.catches(Some(Point::new(1600.0, 300.0))));
        assert!(p.catches(Some(Point::new(1930.0, 210.0))));
        assert!(p.shown_opacity() < 1.0);
        let mut tiny = Pin::new((60, 40), 1.0, screen(), None);
        assert!(!tiny.has_badge());
        tiny.set_through(true);
        assert!(tiny.has_badge());
    }

    #[test]
    fn keys_and_menu_ids_map_to_commands() {
        let mut p = pin();
        assert_eq!(p.key("escape", false), Act::Run(Cmd::Close));
        assert_eq!(p.key("c", true), Act::Run(Cmd::Copy));
        assert_eq!(p.key("c", false), Act::None);
        assert_eq!(p.key("s", true), Act::Run(Cmd::SaveAs));
        assert_eq!(p.key("t", false), Act::Run(Cmd::Through));
        assert_eq!(p.key("o", false), Act::Run(Cmd::Open));
        let menu = p.menu(&EN.menu, true);
        for entry in &menu {
            if let Some(cmd) = entry.cmd {
                assert_eq!(Cmd::from_id(cmd.id()), Some(cmd));
            }
        }
        assert!(menu.iter().any(|e| e.cmd == Some(Cmd::CloseAll)));
        assert!(
            !p.menu(&EN.menu, false)
                .iter()
                .any(|e| e.cmd == Some(Cmd::CloseAll))
        );
        let ticked: Vec<_> = menu.iter().filter(|e| e.checked).collect();
        assert_eq!(ticked.len(), 1);
        assert_eq!(ticked[0].cmd, Some(Cmd::Opacity(100)));
        assert_eq!(Cmd::from_id(3), None);
    }
}
