use crate::capture::{self, OutputInfo};
use crate::editor::bar::Cmd;
use crate::editor::mark::Mark;
use crate::editor::model::{Act, Editing, Setup as EditorSetup};
use crate::geom::{self, Handle, PixelRect, Point, Rect};
use crate::i18n::Strings;
use crate::record::RecordRequest;
use crate::scroll::ScrollRequest;
use crate::shot::{Area, Kind, Mode};
use crate::theme::Color;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Aim,
    Adjust,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Escape,
    Enter,
    Space,
    Tab,
    BackTab,
    Backspace,
    Delete,
    Left,
    Right,
    Up,
    Down,
    Char(char),
}

impl Key {
    pub fn named(name: &str) -> Option<Key> {
        let mut chars = name.chars();
        match name {
            "escape" => Some(Key::Escape),
            "enter" | "return" => Some(Key::Enter),
            "space" | " " => Some(Key::Space),
            "tab" => Some(Key::Tab),
            "backtab" => Some(Key::BackTab),
            "backspace" => Some(Key::Backspace),
            "delete" => Some(Key::Delete),
            "left" => Some(Key::Left),
            "right" => Some(Key::Right),
            "up" => Some(Key::Up),
            "down" => Some(Key::Down),
            _ => match (chars.next(), chars.next()) {
                (Some(c), None) => Some(Key::Char(c)),
                _ => None,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub command: bool,
    pub shift: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BarAction {
    Kind(Kind),
    Mode(Mode),
    Delay,
    Audio,
    Mic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BarState {
    pub kind: Kind,
    pub mode: Mode,
    pub delay: u32,
    pub audio: bool,
    pub mic: bool,
    pub visible: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chrome {
    pub handles: bool,
    pub guides: bool,
    pub loupe: bool,
    pub size_pill: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub kind: Kind,
    pub rect: Rect,
    pub crop: PixelRect,
    pub scale: Option<f64>,
    pub delay: u32,
    pub full: bool,
    pub what: String,
    pub area: Area,
    pub marks: Vec<Mark>,
    pub copy_only: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Ignored,
    Handled,
    Cancel,
    Fire(Plan),
    Ocr(Plan),
    Pin(Plan),
    Record(RecordRequest),
    Scroll(ScrollRequest),
}

impl Outcome {
    pub fn handled(&self) -> bool {
        !matches!(self, Outcome::Ignored)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Op {
    New(Point),
    Resize(Handle, Rect, Point),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Surface {
    pub output: OutputInfo,
    pub rect: Rect,
    pub frame: (u32, u32),
}

#[derive(Clone, Debug)]
pub struct Setup {
    pub kind: Kind,
    pub kinds: Vec<Kind>,
    pub delays: Vec<u32>,
    pub delay: usize,
    pub audio: bool,
    pub mic: bool,
    pub has_windows: bool,
    pub handle: f64,
    pub home: usize,
    pub editor: Option<EditorSetup>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Prefs {
    pub delay: usize,
    pub audio: bool,
    pub mic: bool,
}

impl Prefs {
    /// What the next overlay starts from. The delay is carried over; the sound and the
    /// microphone go back to the configuration, so that a microphone switched on for
    /// one recording is not on in the next one.
    pub fn fresh(self, audio: bool, mic: bool) -> Prefs {
        Prefs {
            delay: self.delay,
            audio,
            mic,
        }
    }
}

pub struct Model {
    surfaces: Vec<Surface>,
    home: usize,
    windows: Vec<Rect>,
    kinds: Vec<Kind>,
    delays: Vec<u32>,
    has_windows: bool,
    handle: f64,
    kind: Kind,
    mode: Mode,
    delay: usize,
    audio: bool,
    mic: bool,
    drag: Rect,
    mouse: Point,
    phase: Phase,
    op: Option<Op>,
    hover: Option<usize>,
    what: Option<String>,
    clicks: usize,
    editor_setup: Option<EditorSetup>,
    editor: Option<Editing>,
    shift: bool,
}

pub const ZOOM: f64 = 12.0;
pub const CELLS: u32 = 13;

#[derive(Clone, Debug, PartialEq)]
pub struct Loupe {
    pub surface: usize,
    pub pixel: (u32, u32),
    pub lens: Rect,
    pub readout: Rect,
}

impl Model {
    pub fn new(shots: Vec<(OutputInfo, (u32, u32))>, windows: Vec<Rect>, setup: Setup) -> Model {
        let bounds = capture::bounds(shots.iter().map(|s| &s.0));
        let surfaces: Vec<Surface> = shots
            .into_iter()
            .map(|(output, frame)| Surface {
                rect: Rect::new(
                    output.x - bounds.x,
                    output.y - bounds.y,
                    output.width,
                    output.height,
                ),
                output,
                frame,
            })
            .collect();
        let kinds = if setup.kinds.is_empty() {
            vec![setup.kind]
        } else {
            setup.kinds
        };
        let delays = if setup.delays.is_empty() {
            vec![0]
        } else {
            setup.delays
        };
        Model {
            home: setup.home.min(surfaces.len().saturating_sub(1)),
            surfaces,
            windows,
            kind: setup.kind,
            delay: setup.delay % delays.len(),
            kinds,
            delays,
            has_windows: setup.has_windows,
            handle: setup.handle,
            mode: Mode::Region,
            audio: setup.audio,
            mic: setup.mic,
            drag: Rect::default(),
            mouse: Point::new(-1000.0, -1000.0),
            phase: Phase::Aim,
            op: None,
            hover: None,
            what: None,
            clicks: 0,
            editor_setup: setup.editor,
            editor: None,
            shift: false,
        }
    }

    // ---- surfaces

    pub fn surfaces(&self) -> &[Surface] {
        &self.surfaces
    }

    pub fn spans(&self) -> bool {
        self.surfaces.len() > 1
    }

    pub fn home(&self) -> usize {
        self.home
    }

    pub fn view_size(&self) -> (f64, f64) {
        let b = capture::bounds(self.surfaces.iter().map(|s| &s.output));
        (b.w, b.h)
    }

    pub fn view_rect(&self) -> Rect {
        let (w, h) = self.view_size();
        Rect::new(0.0, 0.0, w, h)
    }

    pub fn surface_rect(&self, i: usize) -> Rect {
        self.surfaces.get(i).map(|s| s.rect).unwrap_or_default()
    }

    pub fn surface_at(&self, p: Point) -> Option<usize> {
        (0..self.surfaces.len()).find(|&i| self.surface_rect(i).contains(p))
    }

    pub fn surface_for(&self, r: &Rect) -> usize {
        let best = (0..self.surfaces.len())
            .map(|i| {
                let a = r.clamp_to(&self.surface_rect(i));
                (i, a.w * a.h)
            })
            .max_by(|a, b| a.1.total_cmp(&b.1));
        match best {
            Some((i, area)) if area > 0.0 => i,
            _ => self.home,
        }
    }

    pub fn scale_of(&self, i: usize) -> f64 {
        self.surfaces
            .get(i)
            .map_or(1.0, |s| f64::from(s.frame.0) / s.rect.w.max(1.0))
    }

    pub fn scale_for(&self, r: &Rect) -> f64 {
        let scales = (0..self.surfaces.len()).map(|i| {
            let a = r.clamp_to(&self.surface_rect(i));
            (a.w * a.h > 0.0, self.scale_of(i))
        });
        let touched = scales
            .clone()
            .filter(|(hit, _)| *hit)
            .map(|(_, k)| k)
            .fold(0.0, f64::max);
        if touched > 0.0 {
            touched
        } else {
            scales.map(|(_, k)| k).fold(f64::MIN_POSITIVE, f64::max)
        }
    }

    pub fn at(&self, surface: usize, x: f64, y: f64) -> Point {
        let r = self.surface_rect(surface);
        let (w, h) = self.view_size();
        Point::new((x + r.x).clamp(0.0, w), (y + r.y).clamp(0.0, h))
    }

    fn desk_px(&self, k: f64) -> (u32, u32) {
        if let [s] = self.surfaces.as_slice() {
            return s.frame;
        }
        let (w, h) = self.view_size();
        (
            (w * k).round().max(1.0) as u32,
            (h * k).round().max(1.0) as u32,
        )
    }

    // ---- state

    pub fn kind(&self) -> Kind {
        self.kind
    }

    pub fn kinds(&self) -> &[Kind] {
        &self.kinds
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn mouse(&self) -> Point {
        self.mouse
    }

    pub fn has_windows(&self) -> bool {
        self.has_windows
    }

    pub fn clicks(&self) -> usize {
        self.clicks
    }

    pub fn hovering(&self) -> bool {
        self.hover.is_some()
    }

    pub fn selecting(&self) -> bool {
        matches!(self.op, Some(Op::New(_)))
    }

    pub fn prefs(&self) -> Prefs {
        Prefs {
            delay: self.delay,
            audio: self.audio,
            mic: self.mic,
        }
    }

    pub fn seconds(&self) -> u32 {
        self.delays.get(self.delay).copied().unwrap_or(0)
    }

    pub fn bar(&self) -> BarState {
        BarState {
            kind: self.kind,
            mode: self.mode,
            delay: self.seconds(),
            audio: self.audio,
            mic: self.mic,
            visible: self.phase == Phase::Aim && !self.selecting(),
        }
    }

    pub fn chrome(&self) -> Chrome {
        if let Some(ed) = &self.editor {
            return Chrome {
                handles: true,
                guides: false,
                loupe: ed.picking(),
                size_pill: true,
            };
        }
        Chrome {
            handles: self.phase == Phase::Adjust,
            guides: self.phase == Phase::Aim,
            loupe: self.phase == Phase::Aim,
            size_pill: true,
        }
    }

    pub fn hover_window(&self) -> Option<Rect> {
        self.windows
            .iter()
            .find(|w| w.contains(self.mouse))
            .copied()
    }

    pub fn selection(&self) -> Rect {
        if self.phase == Phase::Adjust {
            return self.drag;
        }
        match self.mode {
            Mode::Screen => {
                let i = self.surface_at(self.mouse).unwrap_or(self.home);
                self.surface_rect(i)
            }
            Mode::Window => self.hover_window().unwrap_or_default(),
            Mode::Region => self.drag,
        }
    }

    pub fn crop_of(&self, r: &Rect) -> Option<PixelRect> {
        let (w, h) = self.view_size();
        let k = if self.spans() { self.scale_for(r) } else { 1.0 };
        let (fw, fh) = self.desk_px(k);
        geom::crop(r, w, h, fw, fh)
    }

    pub fn size_label(&self) -> Option<String> {
        let sel = self.selection();
        if sel.is_empty() || !self.chrome().size_pill {
            return None;
        }
        self.crop_of(&sel).map(|c| format!("{} × {}", c.w, c.h))
    }

    pub fn area_of(&self, r: Rect) -> Area {
        let i = self.surface_for(&r);
        let s = self.surface_rect(i);
        Area {
            output: self.surfaces[i].output.name.clone(),
            rect: r.translate(-s.x, -s.y),
        }
    }

    pub fn what(&self, t: &Strings) -> String {
        if self.phase == Phase::Adjust
            && let Some(w) = &self.what
        {
            return w.clone();
        }
        format!("{} · {}", t.modes[self.mode.index()], crate::files::clock())
    }

    pub fn cursor(&self) -> &'static str {
        if let Some(ed) = &self.editor {
            return ed.cursor_for(&self.selection(), self.mouse);
        }
        if self.phase == Phase::Adjust {
            geom::hit_handle(&self.selection(), self.mouse, self.handle)
                .map_or("crosshair", Handle::cursor)
        } else {
            "crosshair"
        }
    }

    // ---- loupe

    pub fn loupe_pixel(&self) -> (usize, (u32, u32)) {
        let i = self.surface_at(self.mouse).unwrap_or(self.home);
        let r = self.surface_rect(i);
        let k = self.scale_of(i);
        let (fw, fh) = self.surfaces.get(i).map_or((1, 1), |s| s.frame);
        let fw = f64::from(fw.saturating_sub(1));
        let fh = f64::from(fh.saturating_sub(1));
        (
            i,
            (
                ((self.mouse.x - r.x) * k).floor().clamp(0.0, fw) as u32,
                ((self.mouse.y - r.y) * k).floor().clamp(0.0, fh) as u32,
            ),
        )
    }

    pub fn loupe(&self, readout_h: f64) -> Option<Loupe> {
        let (w, h) = self.view_size();
        let m = self.mouse;
        let inside = m.x >= 0.0 && m.y >= 0.0 && m.x <= w && m.y <= h;
        if !self.chrome().loupe || !inside || !self.hovering() || self.selecting() {
            return None;
        }
        let (surface, pixel) = self.loupe_pixel();
        let bounds = self.surface_rect(surface);
        let size = f64::from(CELLS) * ZOOM + 2.0;
        let total = size + readout_h + 6.0;
        let x = if m.x + 24.0 + size > bounds.right().min(w) {
            m.x - 24.0 - size
        } else {
            m.x + 24.0
        };
        let y = if m.y + 24.0 + total > bounds.bottom().min(h) {
            m.y - 24.0 - total
        } else {
            m.y + 24.0
        };
        Some(Loupe {
            surface,
            pixel,
            lens: Rect::new(x, y, size, size),
            readout: Rect::new(x, y + size + 6.0, size, readout_h),
        })
    }

    // ---- actions

    pub fn bar_action(&mut self, a: BarAction) {
        match a {
            BarAction::Kind(k) => self.kind = k,
            BarAction::Mode(m) => self.set_mode(m),
            BarAction::Delay => self.delay = (self.delay + 1) % self.delays.len().max(1),
            BarAction::Audio => self.audio = !self.audio,
            BarAction::Mic => self.mic = !self.mic,
        }
    }

    pub fn set_mode(&mut self, m: Mode) {
        self.mode = if m == Mode::Window && !self.has_windows {
            Mode::Region
        } else {
            m
        };
    }

    pub fn set_selection(&mut self, r: Rect) {
        self.drag = r.clamp_to(&self.view_rect());
    }

    /// A recording stays on one display: the part of the selection on the display that
    /// holds most of it, in that display's own coordinates and pixels.
    pub fn single_output(&self, r: &Rect) -> Option<(OutputInfo, Rect, PixelRect, f64)> {
        let i = self.surface_for(r);
        let s = self.surfaces.get(i)?;
        let local = r.clamp_to(&s.rect).translate(-s.rect.x, -s.rect.y);
        let crop = geom::crop(&local, s.rect.w, s.rect.h, s.frame.0, s.frame.1)?;
        Some((s.output.clone(), local, crop, self.scale_of(i)))
    }

    fn plan(&self, r: Rect, t: &Strings) -> Option<Plan> {
        let crop = self.crop_of(&r)?;
        Some(Plan {
            kind: self.kind,
            rect: r,
            crop,
            scale: self.spans().then(|| self.scale_for(&r)),
            delay: self.seconds(),
            full: self.mode == Mode::Screen,
            what: self.what(t),
            area: self.area_of(r),
            marks: Vec::new(),
            copy_only: false,
        })
    }

    pub fn confirm(&mut self, t: &Strings) -> Outcome {
        if self.editor.is_some() {
            return self.editor_command(Cmd::Done, t);
        }
        let mut plan = match self.plan(self.selection(), t) {
            Some(plan) => plan,
            None => return Outcome::Handled,
        };
        plan.delay = 0;
        Outcome::Fire(plan)
    }

    pub fn capture_now(&mut self, t: &Strings) -> Outcome {
        if self.phase == Phase::Adjust {
            self.confirm(t)
        } else {
            self.fire(true, t)
        }
    }

    fn select_all(&mut self, t: &Strings) -> Outcome {
        self.drag = self.view_rect();
        self.mode = Mode::Region;
        self.fire(false, t)
    }

    fn fire(&mut self, quick: bool, t: &Strings) -> Outcome {
        if self.mode == Mode::Window && self.hover_window().is_none() {
            return Outcome::Handled;
        }
        let sel = self.selection();
        let r = if sel.usable() { sel } else { self.view_rect() };
        let Some(plan) = self.plan(r, t) else {
            return Outcome::Handled;
        };
        match self.kind {
            Kind::Video | Kind::Gif => {
                let Some((output, area, crop, k)) = self.single_output(&r) else {
                    return Outcome::Handled;
                };
                Outcome::Record(RecordRequest {
                    kind: self.kind,
                    output,
                    area,
                    crop,
                    k,
                    full: self.mode == Mode::Screen,
                    delay: plan.delay,
                    audio: self.audio,
                    mic: self.mic,
                })
            }
            Kind::Scroll => {
                let Some((output, area, crop, k)) = self.single_output(&r) else {
                    return Outcome::Handled;
                };
                Outcome::Scroll(ScrollRequest {
                    output,
                    area,
                    crop,
                    k,
                })
            }
            Kind::Photo if !quick && plan.delay == 0 => {
                self.what = Some(plan.what);
                self.drag = r;
                self.mode = Mode::Region;
                self.phase = Phase::Adjust;
                self.home = self.surface_for(&r);
                self.editor = self.editor_setup.clone().map(Editing::new);
                Outcome::Handled
            }
            _ => {
                self.drag = r;
                Outcome::Fire(plan)
            }
        }
    }

    // ---- editor

    pub fn editor(&self) -> Option<&Editing> {
        self.editor.as_ref()
    }

    pub fn picking(&self) -> bool {
        self.editor.as_ref().is_some_and(Editing::picking)
    }

    pub fn set_shift(&mut self, shift: bool) {
        self.shift = shift;
    }

    pub fn pick(&mut self, c: Color) {
        if let Some(ed) = self.editor.as_mut() {
            ed.pick(c);
        }
    }

    pub fn end_flash(&mut self, tick: u32) -> bool {
        self.editor.as_mut().is_some_and(|ed| ed.end_flash(tick))
    }

    pub fn unlock(&mut self) {
        if let Some(ed) = self.editor.as_mut() {
            ed.set_busy(false);
        }
    }

    pub fn editor_command(&mut self, c: Cmd, t: &Strings) -> Outcome {
        let Some(ed) = self.editor.as_mut() else {
            return Outcome::Ignored;
        };
        let act = ed.command(c);
        self.act(act, t)
    }

    fn act(&mut self, act: Act, t: &Strings) -> Outcome {
        let (pin, ocr, copy_only) = match act {
            Act::Ignored => return Outcome::Ignored,
            Act::Handled => return Outcome::Handled,
            Act::Cancel => return Outcome::Cancel,
            Act::Save { copy_only } => (false, false, copy_only),
            Act::Ocr => (false, true, false),
            Act::Pin => (true, false, false),
        };
        let Some(mut plan) = self.plan(self.selection(), t) else {
            self.unlock();
            return Outcome::Handled;
        };
        plan.delay = 0;
        if ocr {
            return Outcome::Ocr(plan);
        }
        plan.marks = self
            .editor
            .as_ref()
            .map(|ed| ed.marks().to_vec())
            .unwrap_or_default();
        plan.copy_only = copy_only;
        if pin {
            Outcome::Pin(plan)
        } else {
            Outcome::Fire(plan)
        }
    }

    // ---- input

    pub fn key(&mut self, key: Key, mods: Mods, t: &Strings) -> Outcome {
        self.key_text(key, mods, None, t)
    }

    pub fn key_text(&mut self, key: Key, mods: Mods, text: Option<&str>, t: &Strings) -> Outcome {
        self.shift = mods.shift;
        if let Some(ed) = self.editor.as_mut() {
            let act = ed.key(key, mods, text);
            return self.act(act, t);
        }
        match key {
            Key::Escape => return Outcome::Cancel,
            Key::Enter => {
                return if self.phase == Phase::Adjust {
                    self.confirm(t)
                } else {
                    self.fire(false, t)
                };
            }
            _ if self.phase != Phase::Aim => return Outcome::Ignored,
            Key::Char('a' | 'A') if mods.command => return self.select_all(t),
            Key::Space if self.has_windows => self.set_mode(Mode::Window),
            Key::Tab if mods.shift => {
                let m = self.mode.cycle(-1, self.has_windows);
                self.set_mode(m);
            }
            Key::Tab => {
                let m = self.mode.cycle(1, self.has_windows);
                self.set_mode(m);
            }
            Key::BackTab => {
                let m = self.mode.cycle(-1, self.has_windows);
                self.set_mode(m);
            }
            _ if mods.command => return Outcome::Ignored,
            Key::Char('t' | 'T') if self.kind.takes_delay() => self.bar_action(BarAction::Delay),
            Key::Char('r' | 'R') => {
                let i = self.kinds.iter().position(|k| *k == self.kind).unwrap_or(0);
                let next = self.kinds[(i + 1) % self.kinds.len()];
                self.bar_action(BarAction::Kind(next));
            }
            Key::Char('a' | 'A') if self.kind == Kind::Video => self.bar_action(BarAction::Audio),
            Key::Char('m' | 'M') if self.kind == Kind::Video => self.bar_action(BarAction::Mic),
            _ => return Outcome::Ignored,
        }
        Outcome::Handled
    }

    pub fn enter(&mut self, surface: usize) {
        self.hover = Some(surface);
    }

    pub fn leave(&mut self, surface: usize) {
        if self.hover == Some(surface) {
            self.hover = None;
        }
    }

    pub fn press(&mut self, p: Point, primary: bool, clicks: usize, t: &Strings) -> Outcome {
        self.mouse = p;
        self.clicks = clicks;
        if !primary {
            return Outcome::Ignored;
        }
        if let Some(ed) = self.editor.as_mut() {
            ed.press(p, self.drag);
            return Outcome::Handled;
        }
        if self.phase == Phase::Adjust {
            let sel = self.selection();
            if let Some(h) = geom::hit_handle(&sel, p, self.handle) {
                self.op = Some(Op::Resize(h, sel, p));
                return Outcome::Handled;
            }
            self.phase = Phase::Aim;
            self.mode = Mode::Region;
            self.what = None;
        } else if self.mode != Mode::Region {
            return self.fire(false, t);
        }
        self.op = Some(Op::New(p));
        self.drag = Rect::new(p.x, p.y, 0.0, 0.0);
        Outcome::Handled
    }

    pub fn motion(&mut self, p: Point) {
        self.mouse = p;
        let view = self.view_size();
        if let Some(ed) = self.editor.as_mut() {
            if let Some(r) = ed.drag(p, self.shift, view) {
                self.set_selection(r);
            }
            return;
        }
        match self.op {
            Some(Op::New(from)) => self.drag = Rect::from_points(from, p),
            Some(Op::Resize(h, start, origin)) => {
                self.drag =
                    geom::drag_handle(h, &start, p.x - origin.x, p.y - origin.y, &self.view_rect());
            }
            None => {}
        }
    }

    pub fn release(&mut self, p: Point, t: &Strings) -> Outcome {
        self.mouse = p;
        if let Some(ed) = self.editor.as_mut() {
            if !ed.dragging() {
                return Outcome::Ignored;
            }
            if let Some(r) = ed.release(self.drag) {
                self.drag = r;
            }
            if self.spans() {
                self.home = self.surface_for(&self.drag);
            }
            return Outcome::Handled;
        }
        match self.op.take() {
            Some(Op::New(_)) => {
                if self.phase == Phase::Aim && self.mode == Mode::Region && self.drag.usable() {
                    return self.fire(false, t);
                }
                if !self.drag.usable() {
                    self.drag = Rect::default();
                }
                Outcome::Handled
            }
            Some(Op::Resize(..)) => {
                if self.spans() {
                    self.home = self.surface_for(&self.drag);
                }
                Outcome::Handled
            }
            None => Outcome::Ignored,
        }
    }
}

/// The key hints under the capture bar.
pub fn hint_text(t: &Strings, kind: Kind, has_windows: bool) -> String {
    let hint = match kind {
        Kind::Scroll => t.scroll_hint.to_owned(),
        Kind::Text => (t.scan_hint)(t.read_text),
        Kind::Qr => (t.scan_hint)(t.read_qr),
        Kind::Video => (t.rec_hint)(true),
        Kind::Gif => (t.rec_hint)(false),
        Kind::Photo => t.shot_hint.to_owned(),
    };
    if has_windows {
        hint
    } else {
        hint.split("     ")
            .filter(|p| *p != t.window_key)
            .collect::<Vec<_>>()
            .join("     ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::EN;

    fn out(name: &str, x: f64, y: f64, w: f64, h: f64) -> OutputInfo {
        OutputInfo {
            name: name.into(),
            x,
            y,
            width: w,
            height: h,
        }
    }

    fn setup() -> Setup {
        Setup {
            kind: Kind::Photo,
            kinds: vec![Kind::Photo, Kind::Video, Kind::Text],
            delays: vec![0, 3, 10],
            delay: 0,
            audio: true,
            mic: false,
            has_windows: true,
            handle: 9.0,
            home: 0,
            editor: None,
        }
    }

    fn retina() -> Model {
        Model::new(
            vec![(out("1", 0.0, 0.0, 1470.0, 956.0), (2940, 1912))],
            vec![
                Rect::new(100.0, 100.0, 600.0, 400.0),
                Rect::new(0.0, 0.0, 1470.0, 956.0),
            ],
            setup(),
        )
    }

    fn pair() -> Model {
        Model::new(
            vec![
                (out("1", 0.0, 0.0, 1470.0, 956.0), (2940, 1912)),
                (out("2", -1920.0, -124.0, 1920.0, 1080.0), (1920, 1080)),
            ],
            Vec::new(),
            Setup {
                has_windows: false,
                ..setup()
            },
        )
    }

    fn drag(m: &mut Model, from: (f64, f64), to: (f64, f64)) -> Outcome {
        assert_eq!(
            m.press(Point::new(from.0, from.1), true, 1, &EN),
            Outcome::Handled
        );
        m.motion(Point::new((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0));
        m.motion(Point::new(to.0, to.1));
        m.release(Point::new(to.0, to.1), &EN)
    }

    fn plan(o: Outcome) -> Plan {
        match o {
            Outcome::Fire(p) => p,
            other => panic!("expected a capture, got {other:?}"),
        }
    }

    #[test]
    fn drag_then_enter_captures_selection_times_scale() {
        let mut m = retina();
        assert!(m.bar().visible);
        assert_eq!(
            m.press(Point::new(100.0, 50.0), true, 1, &EN),
            Outcome::Handled
        );
        assert!(m.selecting() && !m.bar().visible);
        m.motion(Point::new(400.0, 250.0));
        assert_eq!(m.size_label().as_deref(), Some("600 × 400"));
        assert_eq!(m.release(Point::new(400.0, 250.0), &EN), Outcome::Handled);
        assert_eq!(m.phase(), Phase::Adjust);
        assert!(m.chrome().handles && !m.chrome().loupe);
        assert!(!m.bar().visible);
        let p = plan(m.key(Key::Enter, Mods::default(), &EN));
        assert_eq!(p.rect, Rect::new(100.0, 50.0, 300.0, 200.0));
        assert_eq!(
            p.crop,
            PixelRect {
                x: 200,
                y: 100,
                w: 600,
                h: 400
            }
        );
        assert_eq!(p.scale, None);
        assert_eq!(p.delay, 0);
        assert_eq!(p.area.output, "1");
        assert_eq!(p.area.rect, Rect::new(100.0, 50.0, 300.0, 200.0));
        assert!(p.what.starts_with("area · "));
    }

    #[test]
    fn a_click_without_a_drag_selects_nothing() {
        let mut m = retina();
        assert_eq!(drag(&mut m, (10.0, 10.0), (11.0, 11.0)), Outcome::Handled);
        assert_eq!(m.phase(), Phase::Aim);
        assert!(m.selection().is_empty());
        assert_eq!(m.size_label(), None);
        assert_eq!(
            m.press(Point::new(5.0, 5.0), false, 1, &EN),
            Outcome::Ignored
        );
        assert_eq!(m.release(Point::new(5.0, 5.0), &EN), Outcome::Ignored);
    }

    #[test]
    fn handles_resize_and_the_inside_moves() {
        let mut m = retina();
        drag(&mut m, (100.0, 100.0), (300.0, 300.0));
        assert_eq!(m.selection(), Rect::new(100.0, 100.0, 200.0, 200.0));
        m.motion(Point::new(300.0, 300.0));
        assert_eq!(m.cursor(), "se-resize");
        assert_eq!(
            drag(&mut m, (300.0, 300.0), (350.0, 320.0)),
            Outcome::Handled
        );
        assert_eq!(m.selection(), Rect::new(100.0, 100.0, 250.0, 220.0));
        m.motion(Point::new(200.0, 200.0));
        assert_eq!(m.cursor(), "move");
        drag(&mut m, (200.0, 200.0), (150.0, 190.0));
        assert_eq!(m.selection(), Rect::new(50.0, 90.0, 250.0, 220.0));
        drag(&mut m, (200.0, 200.0), (-5000.0, -5000.0));
        assert_eq!(m.selection(), Rect::new(0.0, 0.0, 250.0, 220.0));
        assert_eq!(m.phase(), Phase::Adjust);
        m.press(Point::new(900.0, 700.0), true, 1, &EN);
        assert_eq!(m.phase(), Phase::Aim);
        assert_eq!(m.cursor(), "crosshair");
        m.motion(Point::new(1000.0, 800.0));
        m.release(Point::new(1000.0, 800.0), &EN);
        assert_eq!(m.selection(), Rect::new(900.0, 700.0, 100.0, 100.0));
    }

    #[test]
    fn keys_match_the_linux_overlay() {
        let mut m = retina();
        assert_eq!(m.key(Key::Tab, Mods::default(), &EN), Outcome::Handled);
        assert_eq!(m.mode(), Mode::Window);
        m.key(Key::Tab, Mods::default(), &EN);
        assert_eq!(m.mode(), Mode::Screen);
        m.key(
            Key::Tab,
            Mods {
                shift: true,
                ..Mods::default()
            },
            &EN,
        );
        assert_eq!(m.mode(), Mode::Window);
        m.key(Key::BackTab, Mods::default(), &EN);
        assert_eq!(m.mode(), Mode::Region);
        m.key(Key::Space, Mods::default(), &EN);
        assert_eq!(m.mode(), Mode::Window);
        assert_eq!(m.seconds(), 0);
        m.key(Key::Char('t'), Mods::default(), &EN);
        assert_eq!((m.seconds(), m.bar().delay), (3, 3));
        m.key(Key::Char('T'), Mods::default(), &EN);
        m.key(Key::Char('t'), Mods::default(), &EN);
        assert_eq!(m.seconds(), 0);
        m.key(Key::Char('r'), Mods::default(), &EN);
        assert_eq!(m.kind(), Kind::Video);
        assert!(m.bar().audio);
        m.key(Key::Char('a'), Mods::default(), &EN);
        m.key(Key::Char('m'), Mods::default(), &EN);
        assert_eq!((m.bar().audio, m.bar().mic), (false, true));
        m.key(Key::Char('r'), Mods::default(), &EN);
        assert_eq!(m.kind(), Kind::Text);
        assert_eq!(
            m.key(Key::Char('t'), Mods::default(), &EN),
            Outcome::Ignored
        );
        m.key(Key::Char('r'), Mods::default(), &EN);
        assert_eq!(m.kind(), Kind::Photo);
        assert_eq!(
            m.key(Key::Char('x'), Mods::default(), &EN),
            Outcome::Ignored
        );
        assert_eq!(
            m.key(
                Key::Char('r'),
                Mods {
                    command: true,
                    shift: false
                },
                &EN
            ),
            Outcome::Ignored
        );
        assert_eq!(m.key(Key::Escape, Mods::default(), &EN), Outcome::Cancel);
        assert_eq!(
            m.prefs(),
            Prefs {
                delay: 0,
                audio: false,
                mic: true
            }
        );
    }

    #[test]
    fn sound_choices_last_for_one_overlay() {
        let mut m = retina();
        m.key(Key::Char('t'), Mods::default(), &EN);
        m.key(Key::Char('r'), Mods::default(), &EN);
        m.key(Key::Char('a'), Mods::default(), &EN);
        m.key(Key::Char('m'), Mods::default(), &EN);
        let left = m.prefs();
        assert_eq!(
            left,
            Prefs {
                delay: 1,
                audio: false,
                mic: true
            }
        );
        // The configuration says sound on, microphone off.
        let next = left.fresh(true, false);
        let mut m = Model::new(
            vec![(out("1", 0.0, 0.0, 1470.0, 956.0), (2940, 1912))],
            Vec::new(),
            Setup {
                kind: Kind::Video,
                delay: next.delay,
                audio: next.audio,
                mic: next.mic,
                ..setup()
            },
        );
        assert_eq!((m.bar().audio, m.bar().mic), (true, false));
        assert_eq!(m.seconds(), 3, "the delay is carried over");
        m.key(Key::Char('m'), Mods::default(), &EN);
        assert!(m.bar().mic);
    }

    #[test]
    fn window_mode_picks_the_front_window_under_the_pointer() {
        let mut m = retina();
        m.set_mode(Mode::Window);
        m.enter(0);
        m.motion(Point::new(150.0, 150.0));
        assert_eq!(m.selection(), Rect::new(100.0, 100.0, 600.0, 400.0));
        m.motion(Point::new(50.0, 50.0));
        assert_eq!(m.selection(), Rect::new(0.0, 0.0, 1470.0, 956.0));
        assert_eq!(
            m.press(Point::new(150.0, 150.0), true, 1, &EN),
            Outcome::Handled
        );
        assert_eq!(m.phase(), Phase::Adjust);
        assert_eq!(m.mode(), Mode::Region);
        let p = plan(m.capture_now(&EN));
        assert_eq!(
            p.crop,
            PixelRect {
                x: 200,
                y: 200,
                w: 1200,
                h: 800
            }
        );
        assert!(p.what.starts_with("window · "));
    }

    #[test]
    fn window_mode_needs_windows() {
        let mut m = pair();
        m.set_mode(Mode::Window);
        assert_eq!(m.mode(), Mode::Region);
        assert_eq!(m.key(Key::Space, Mods::default(), &EN), Outcome::Ignored);
        m.key(Key::Tab, Mods::default(), &EN);
        assert_eq!(m.mode(), Mode::Screen);
        let mut m = Model::new(
            vec![(out("1", 0.0, 0.0, 100.0, 100.0), (100, 100))],
            Vec::new(),
            setup(),
        );
        m.set_mode(Mode::Window);
        m.motion(Point::new(5.0, 5.0));
        assert_eq!(m.key(Key::Enter, Mods::default(), &EN), Outcome::Handled);
        assert_eq!(m.phase(), Phase::Aim);
    }

    #[test]
    fn screen_mode_and_quick_capture() {
        let mut m = pair();
        m.set_mode(Mode::Screen);
        m.motion(Point::new(100.0, 500.0));
        assert_eq!(m.selection(), Rect::new(0.0, 0.0, 1920.0, 1080.0));
        m.motion(Point::new(2000.0, 500.0));
        assert_eq!(m.selection(), Rect::new(1920.0, 124.0, 1470.0, 956.0));
        let p = plan(m.capture_now(&EN));
        assert!(p.full);
        assert_eq!(p.scale, Some(2.0));
        assert_eq!(
            p.crop,
            PixelRect {
                x: 3840,
                y: 248,
                w: 2940,
                h: 1912
            }
        );
        assert_eq!(p.area.output, "1");
        assert_eq!(p.area.rect, Rect::new(0.0, 0.0, 1470.0, 956.0));
    }

    #[test]
    fn selections_cross_displays_with_negative_origins() {
        let mut m = pair();
        assert_eq!(m.view_rect(), Rect::new(0.0, 0.0, 3390.0, 1080.0));
        assert_eq!(m.surface_rect(1), Rect::new(0.0, 0.0, 1920.0, 1080.0));
        assert_eq!(m.surface_rect(0), Rect::new(1920.0, 124.0, 1470.0, 956.0));
        let from = m.at(1, 1820.0, 500.0);
        let to = m.at(1, 2020.0, 700.0);
        assert_eq!(to, Point::new(2020.0, 700.0));
        m.press(from, true, 1, &EN);
        m.motion(to);
        assert_eq!(m.release(to, &EN), Outcome::Handled);
        assert_eq!(m.selection(), Rect::new(1820.0, 500.0, 200.0, 200.0));
        assert_eq!(m.home(), 1);
        let p = plan(m.key(Key::Enter, Mods::default(), &EN));
        assert_eq!(p.scale, Some(2.0));
        assert_eq!(
            p.crop,
            PixelRect {
                x: 3640,
                y: 1000,
                w: 400,
                h: 400
            }
        );
        assert_eq!(p.area.output, "2");
        let mut m = pair();
        drag(&mut m, (100.0, 100.0), (300.0, 200.0));
        let p = plan(m.key(Key::Enter, Mods::default(), &EN));
        assert_eq!(p.scale, Some(1.0));
        assert_eq!(
            p.crop,
            PixelRect {
                x: 100,
                y: 100,
                w: 200,
                h: 100
            }
        );
        assert_eq!(m.at(0, -50.0, 5000.0), Point::new(1870.0, 1080.0));
    }

    #[test]
    fn a_delay_skips_the_adjust_phase() {
        let mut m = retina();
        m.key(Key::Char('t'), Mods::default(), &EN);
        let p = plan(drag(&mut m, (10.0, 10.0), (110.0, 60.0)));
        assert_eq!(p.delay, 3);
        assert_eq!(m.phase(), Phase::Aim);
        assert_eq!(
            p.crop,
            PixelRect {
                x: 20,
                y: 20,
                w: 200,
                h: 100
            }
        );
    }

    #[test]
    fn select_all_and_enter_without_a_selection_take_everything() {
        let mut m = pair();
        let all = Mods {
            command: true,
            shift: false,
        };
        assert_eq!(m.key(Key::Char('a'), all, &EN), Outcome::Handled);
        assert_eq!(m.phase(), Phase::Adjust);
        assert_eq!(m.selection(), m.view_rect());
        let p = plan(m.key(Key::Enter, Mods::default(), &EN));
        assert_eq!((p.crop.w, p.crop.h), (6780, 2160));
        let mut m = retina();
        assert_eq!(m.key(Key::Enter, Mods::default(), &EN), Outcome::Handled);
        assert_eq!(m.selection(), m.view_rect());
        let p = plan(m.key(Key::Enter, Mods::default(), &EN));
        assert_eq!((p.crop.w, p.crop.h), (2940, 1912));
    }

    #[test]
    fn other_kinds_fire_at_once() {
        let mut m = retina();
        m.key(Key::Char('r'), Mods::default(), &EN);
        let Outcome::Record(r) = drag(&mut m, (10.0, 20.0), (110.0, 120.0)) else {
            panic!("expected a recording");
        };
        assert_eq!(r.kind, Kind::Video);
        assert_eq!(r.output.name, "1");
        assert_eq!(r.area, Rect::new(10.0, 20.0, 100.0, 100.0));
        assert_eq!((r.crop.x, r.crop.y, r.crop.w, r.crop.h), (20, 40, 200, 200));
        assert_eq!(r.k, 2.0);
        assert!(!r.full && r.audio && !r.mic);
        assert_eq!(r.delay, 0);
        assert_eq!(m.phase(), Phase::Aim);
    }

    #[test]
    fn a_recording_stays_on_the_display_that_holds_most_of_it() {
        let mut m = pair();
        m.key(Key::Char('r'), Mods::default(), &EN);
        let Outcome::Record(r) = drag(&mut m, (1620.0, 224.0), (2020.0, 424.0)) else {
            panic!("expected a recording");
        };
        assert_eq!(r.output.name, "2");
        assert_eq!(r.area, Rect::new(1620.0, 224.0, 300.0, 200.0));
        assert_eq!((r.crop.w, r.crop.h), (300, 200));
        assert_eq!(r.k, 1.0);
    }

    #[test]
    fn hints_follow_the_kind() {
        assert_eq!(hint_text(&EN, Kind::Photo, true), EN.shot_hint);
        assert!(hint_text(&EN, Kind::Video, true).contains("m  mic"));
        assert!(!hint_text(&EN, Kind::Gif, true).contains("mic"));
        assert!(hint_text(&EN, Kind::Scroll, true).contains("start scrolling"));
        assert!(hint_text(&EN, Kind::Text, true).contains(EN.read_text));
        assert!(hint_text(&EN, Kind::Qr, true).contains(EN.read_qr));
        let bare = hint_text(&EN, Kind::Photo, false);
        assert!(!bare.contains(EN.window_key) && bare.contains("drag  area     tab"));
    }

    #[test]
    fn scrolling_fires_with_its_own_request() {
        let mut m = Model::new(
            vec![(out("1", 0.0, 0.0, 1470.0, 956.0), (2940, 1912))],
            Vec::new(),
            Setup {
                kind: Kind::Scroll,
                kinds: vec![Kind::Photo, Kind::Scroll],
                ..setup()
            },
        );
        let Outcome::Scroll(r) = drag(&mut m, (100.0, 100.0), (500.0, 700.0)) else {
            panic!("expected a scrolling capture");
        };
        assert_eq!(r.area, Rect::new(100.0, 100.0, 400.0, 600.0));
        assert_eq!((r.crop.w, r.crop.h), (800, 1200));
        assert_eq!(r.k, 2.0);
    }

    #[test]
    fn loupe_follows_the_pointer_and_stays_on_its_display() {
        let mut m = retina();
        assert_eq!(m.loupe(24.0), None);
        m.enter(0);
        m.motion(Point::new(100.25, 50.75));
        let l = m.loupe(24.0).unwrap();
        assert_eq!(l.pixel, (200, 101));
        assert_eq!(l.lens, Rect::new(124.25, 74.75, 158.0, 158.0));
        assert_eq!(l.readout, Rect::new(124.25, 238.75, 158.0, 24.0));
        m.motion(Point::new(1460.0, 950.0));
        let l = m.loupe(24.0).unwrap();
        assert_eq!(l.pixel, (2920, 1900));
        assert!(l.lens.right() < 1460.0 && l.readout.bottom() < 950.0);
        m.leave(0);
        assert_eq!(m.loupe(24.0), None);
        m.enter(0);
        drag(&mut m, (10.0, 10.0), (200.0, 200.0));
        assert_eq!(m.loupe(24.0), None);
        let mut m = pair();
        m.enter(1);
        m.motion(Point::new(1900.0, 600.0));
        let l = m.loupe(24.0).unwrap();
        assert_eq!((l.surface, l.pixel), (1, (1900, 600)));
        assert!(l.lens.right() <= 1920.0);
    }

    fn editing() -> Model {
        let c = |r, g, b| Color { r, g, b, a: 1.0 };
        let editor = EditorSetup {
            inks: vec![c(1.0, 0.0, 0.0), c(0.0, 1.0, 0.0)],
            strokes: vec![2.0, 4.0, 8.0],
            bright: c(1.0, 1.0, 1.0),
            ocr: true,
            sizes: None,
            fonts: crate::editor::draw::Fonts {
                text: include_bytes!("../../../assets/fonts/Inter-SemiBold.ttf"),
                digits: include_bytes!("../../../assets/fonts/Inter-Bold.ttf"),
            },
        };
        Model::new(
            vec![(out("1", 0.0, 0.0, 1470.0, 956.0), (2940, 1912))],
            Vec::new(),
            Setup {
                editor: Some(editor),
                ..setup()
            },
        )
    }

    #[test]
    fn a_selection_opens_the_editor_and_enter_saves_the_marks() {
        let mut m = editing();
        assert!(m.editor().is_none());
        drag(&mut m, (100.0, 100.0), (500.0, 400.0));
        assert_eq!(m.phase(), Phase::Adjust);
        assert!(m.editor().is_some());
        assert_eq!(
            m.chrome(),
            Chrome {
                handles: true,
                guides: false,
                loupe: false,
                size_pill: true
            }
        );
        assert_eq!(
            drag(&mut m, (150.0, 150.0), (300.0, 250.0)),
            Outcome::Handled
        );
        assert_eq!(m.selection(), Rect::new(100.0, 100.0, 400.0, 300.0));
        assert_eq!(m.editor().map(|e| e.marks().len()), Some(1));
        assert_eq!(m.release(Point::new(0.0, 0.0), &EN), Outcome::Ignored);
        let p = plan(m.key(Key::Enter, Mods::default(), &EN));
        assert_eq!(p.marks.len(), 1);
        assert!(!p.copy_only);
        assert_eq!((p.crop.w, p.crop.h), (800, 600));
        assert_eq!(
            m.key(Key::Escape, Mods::default(), &EN),
            Outcome::Handled,
            "the editor is locked while the image is stored"
        );
        m.unlock();
        assert_eq!(m.key(Key::Escape, Mods::default(), &EN), Outcome::Cancel);
    }

    #[test]
    fn editor_shortcuts_copy_pin_and_read_text() {
        let cmd = Mods {
            command: true,
            shift: false,
        };
        let mut m = editing();
        drag(&mut m, (100.0, 100.0), (500.0, 400.0));
        drag(&mut m, (150.0, 150.0), (300.0, 250.0));
        let p = plan(m.key(Key::Char('c'), cmd, &EN));
        assert!(p.copy_only && p.marks.len() == 1);
        m.unlock();
        let Outcome::Pin(p) = m.key(Key::Char('p'), cmd, &EN) else {
            panic!("expected a pin");
        };
        assert_eq!(p.marks.len(), 1);
        m.unlock();
        let Outcome::Ocr(p) = m.key(Key::Char('o'), Mods::default(), &EN) else {
            panic!("expected text recognition");
        };
        assert!(p.marks.is_empty());
        assert_eq!(p.rect, Rect::new(100.0, 100.0, 400.0, 300.0));
        let p = plan(m.capture_now(&EN));
        assert_eq!(p.marks.len(), 1);
    }

    #[test]
    fn the_editor_moves_resizes_and_redraws_the_selection() {
        let mut m = editing();
        drag(&mut m, (100.0, 100.0), (500.0, 400.0));
        m.motion(Point::new(100.0, 250.0));
        assert_eq!(m.cursor(), "ew-resize");
        drag(&mut m, (100.0, 250.0), (60.0, 250.0));
        assert_eq!(m.selection(), Rect::new(60.0, 100.0, 440.0, 300.0));
        drag(&mut m, (700.0, 500.0), (900.0, 700.0));
        assert_eq!(m.selection(), Rect::new(700.0, 500.0, 200.0, 200.0));
        assert_eq!(m.phase(), Phase::Adjust);
        m.key(Key::Char('r'), Mods::default(), &EN);
        m.set_shift(true);
        drag(&mut m, (720.0, 520.0), (800.0, 560.0));
        let marks = m.editor().map(|e| e.marks().to_vec()).unwrap_or_default();
        assert_eq!(
            marks[0].bounds().w,
            marks[0].bounds().h,
            "shift makes a square"
        );
        m.key(Key::Char('i'), Mods::default(), &EN);
        assert!(m.picking() && m.chrome().loupe);
        m.pick(Color {
            r: 0.5,
            g: 0.5,
            b: 0.5,
            a: 1.0,
        });
        assert!(!m.picking());
    }
}

#[cfg(test)]
mod key_tests {
    use super::Key;

    #[test]
    fn key_names_from_the_toolkit_map_to_keys() {
        assert_eq!(Key::named("escape"), Some(Key::Escape));
        assert_eq!(Key::named("enter"), Some(Key::Enter));
        assert_eq!(Key::named("space"), Some(Key::Space));
        assert_eq!(Key::named("tab"), Some(Key::Tab));
        assert_eq!(Key::named("t"), Some(Key::Char('t')));
        assert_eq!(Key::named("ş"), Some(Key::Char('ş')));
        assert_eq!(Key::named("f5"), None);
        assert_eq!(Key::named(""), None);
    }
}
