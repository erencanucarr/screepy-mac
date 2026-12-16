use super::bar::{Cmd, View};
use super::draw::Fonts;
use super::mark::{self, Edges, FONTS, History, Mark, REDACT, Shape, Tool};
use super::text;
use crate::geom::{Point, Rect};
use crate::overlay::{Key, Mods};
use crate::theme::Color;

pub type Sizes = [f64; Tool::ALL.len()];

#[derive(Clone, Debug)]
pub struct Setup {
    pub inks: Vec<Color>,
    pub strokes: Vec<f64>,
    pub bright: Color,
    pub ocr: bool,
    pub sizes: Option<Sizes>,
    pub fonts: Fonts,
}

#[derive(Clone, Copy, Debug)]
enum Op {
    Resize { e: Edges, from: Rect, p: Point },
    Move { from: Rect, p: Point },
    New { from: Rect, p: Point },
    Mark { p: Point },
    Draw,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Typing {
    pub at: Point,
    pub color: Color,
    pub size: f64,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Ignored,
    Handled,
    Cancel,
    Save { copy_only: bool },
    Ocr,
    Pin,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub frame: Rect,
    pub caret: Rect,
    pub color: Color,
}

pub const PREVIEW_MS: u64 = 900;

pub struct Editing {
    inks: Vec<Color>,
    strokes: Vec<f64>,
    fonts: Fonts,
    ocr_ready: bool,
    tool: Tool,
    ink: usize,
    custom: Color,
    sizes: Sizes,
    preview: bool,
    tick: u32,
    picking: bool,
    history: History,
    live: Option<Mark>,
    picked: Option<usize>,
    nudge: Point,
    op: Option<Op>,
    busy: bool,
    popped: bool,
    lane: usize,
    typing: Option<Typing>,
}

impl Editing {
    pub fn new(setup: Setup) -> Editing {
        let base = setup
            .strokes
            .get(1)
            .or(setup.strokes.first())
            .copied()
            .map_or(4.0, mark::clamp_size);
        Editing {
            sizes: setup.sizes.unwrap_or([base; Tool::ALL.len()]),
            inks: setup.inks,
            strokes: setup.strokes,
            fonts: setup.fonts,
            ocr_ready: setup.ocr,
            tool: Tool::Pen,
            ink: 0,
            custom: setup.bright,
            preview: false,
            tick: 0,
            picking: false,
            history: History::default(),
            live: None,
            picked: None,
            nudge: Point::default(),
            op: None,
            busy: false,
            popped: false,
            lane: 0,
            typing: None,
        }
    }

    // ---- state

    pub fn inks(&self) -> &[Color] {
        &self.inks
    }

    pub fn strokes(&self) -> &[f64] {
        &self.strokes
    }

    pub fn fonts(&self) -> &Fonts {
        &self.fonts
    }

    pub fn sizes(&self) -> Sizes {
        self.sizes
    }

    pub fn tool(&self) -> Tool {
        self.tool
    }

    pub fn marks(&self) -> &[Mark] {
        &self.history.marks
    }

    pub fn picking(&self) -> bool {
        self.picking
    }

    pub fn popped(&self) -> bool {
        self.popped
    }

    pub fn lane(&self) -> usize {
        self.lane
    }

    pub fn busy(&self) -> bool {
        self.busy
    }

    pub fn set_busy(&mut self, busy: bool) {
        self.busy = busy;
    }

    pub fn typing(&self) -> Option<&Typing> {
        self.typing.as_ref()
    }

    pub fn tick(&self) -> u32 {
        self.tick
    }

    pub fn previewing(&self) -> bool {
        self.preview
    }

    pub fn drawing(&self) -> bool {
        matches!(
            self.op,
            Some(Op::Resize { .. } | Op::Move { .. } | Op::New { .. } | Op::Draw)
        )
    }

    pub fn dragging(&self) -> bool {
        self.op.is_some()
    }

    pub fn colour(&self) -> Color {
        self.inks.get(self.ink).copied().unwrap_or(self.custom)
    }

    fn sized(&self) -> Option<(usize, Tool, f64)> {
        let i = self.picked?;
        let m = self.history.marks.get(i)?;
        Some((i, m.tool, m.size()?))
    }

    pub fn size(&self) -> f64 {
        self.sized()
            .map_or(self.sizes[self.tool.index()], |(_, _, s)| s)
    }

    pub fn view(&self) -> View {
        View {
            tool: self.tool,
            ink: self.ink,
            colour: self.colour(),
            custom: self.custom,
            picking: self.picking,
            size: self.size(),
            can_undo: self.history.can_undo(),
            can_redo: self.history.can_redo(),
            ocr: self.ocr_ready,
            popped: self.popped,
        }
    }

    // ---- commands

    pub fn command(&mut self, c: Cmd) -> Act {
        if self.busy {
            return Act::Handled;
        }
        match c {
            Cmd::Tool(t) => self.use_tool(t),
            Cmd::Ink(i) => self.tint(i),
            Cmd::Pick => self.toggle_pick(),
            Cmd::Size(i) => {
                if let Some(size) = self.strokes.get(i).copied() {
                    self.set_size(size);
                }
            }
            Cmd::Grow(d) => self.step_size(d),
            Cmd::Pop(lane) => {
                self.lane = lane;
                self.popped = !self.popped;
            }
            Cmd::Undo => self.undo(),
            Cmd::Redo => self.redo(),
            Cmd::Ocr => return self.ocr(),
            Cmd::Pin => return self.pin(),
            Cmd::Save | Cmd::Done => return self.save(false),
            Cmd::Copy => return self.save(true),
            Cmd::Cancel => return Act::Cancel,
        }
        Act::Handled
    }

    fn use_tool(&mut self, t: Tool) {
        self.commit_word();
        self.picking = false;
        self.tool = t;
        if t != Tool::Select {
            self.picked = None;
        }
    }

    fn tint(&mut self, i: usize) {
        self.ink = i.min(self.inks.len());
        self.picking = false;
        let c = self.colour();
        if let Some(p) = self.picked
            && let Some(m) = self.history.marks.get(p)
            && m.tool != Tool::Blur
            && m.color != c
        {
            let m = Mark {
                color: c,
                ..m.clone()
            };
            self.history.replace(p, m);
        }
    }

    fn toggle_pick(&mut self) {
        self.commit_word();
        self.picking = !self.picking;
        self.popped = false;
    }

    pub fn pick(&mut self, c: Color) {
        if !self.picking {
            return;
        }
        self.commit_word();
        self.popped = false;
        self.preview = false;
        self.history.settle();
        self.custom = c;
        self.tint(self.inks.len());
    }

    fn step_size(&mut self, d: i32) {
        self.set_size(mark::step_size(self.size(), d));
    }

    fn set_size(&mut self, size: f64) {
        let size = mark::clamp_size(size);
        let picked = self.sized();
        let tool = match picked {
            Some((i, tool, _)) => {
                self.history.resize(i, size);
                tool
            }
            None => self.tool,
        };
        self.sizes[tool.index()] = size;
        if picked.is_none()
            && let Some(ty) = self.typing.as_mut()
        {
            ty.size = Tool::Text.extent(size);
        }
        if let Some((i, _, _)) = picked {
            self.refit(i);
        }
        self.flash();
    }

    fn refit(&mut self, i: usize) {
        let word = match self.history.marks.get(i).map(|m| &m.shape) {
            Some(Shape::Text { text, size, .. }) => Some((text.clone(), *size)),
            _ => None,
        };
        if let Some((text, size)) = word {
            let (w, h) = text::measure(self.fonts.text, &text, size);
            self.history.refit(i, w, h);
        }
    }

    fn flash(&mut self) {
        self.tick = self.tick.wrapping_add(1);
        self.preview = true;
    }

    pub fn end_flash(&mut self, tick: u32) -> bool {
        if self.tick != tick || !self.preview {
            return false;
        }
        self.preview = false;
        true
    }

    fn undo(&mut self) {
        self.commit_word();
        self.history.undo();
        self.picked = None;
    }

    fn redo(&mut self) {
        self.history.redo();
        self.picked = None;
    }

    fn remove(&mut self) {
        if let Some(p) = self.picked.take() {
            self.history.remove(p);
        }
    }

    fn push_picked(&mut self, dx: f64, dy: f64) -> Act {
        let Some(i) = self.picked else {
            return Act::Ignored;
        };
        if let Some(m) = self.history.marks.get(i) {
            let m = m.shifted(dx, dy);
            self.history.replace(i, m);
        }
        Act::Handled
    }

    // ---- text entry

    fn start_word(&mut self, at: Point) {
        let size = Tool::Text.extent(self.sizes[Tool::Text.index()]);
        let (_, h) = text::measure(self.fonts.text, "Ag", size);
        self.typing = Some(Typing {
            at: Point::new(at.x, at.y - h / 2.0),
            color: self.colour(),
            size,
            text: String::new(),
        });
    }

    fn hide_word(&mut self) {
        self.typing = None;
    }

    fn commit_word(&mut self) {
        let Some(ty) = self.typing.take() else {
            return;
        };
        if ty.text.trim().is_empty() {
            return;
        }
        let (w, h) = text::measure(self.fonts.text, &ty.text, ty.size);
        self.history.push(Mark {
            tool: Tool::Text,
            color: ty.color,
            width: 0.0,
            shape: Shape::Text {
                at: ty.at,
                text: ty.text,
                size: ty.size,
                w,
                h,
            },
        });
    }

    pub fn type_text(&mut self, text: &str) -> bool {
        let Some(ty) = self.typing.as_mut() else {
            return false;
        };
        ty.text.extend(text.chars().filter(|c| !c.is_control()));
        true
    }

    pub fn entry(&self) -> Option<Entry> {
        let ty = self.typing.as_ref()?;
        let (w, h) = text::measure(self.fonts.text, &ty.text, ty.size);
        Some(Entry {
            frame: Rect::new(
                ty.at.x - 4.0,
                ty.at.y - 4.0,
                w.max(ty.size * 0.3) + 8.0,
                h + 8.0,
            ),
            caret: Rect::new(ty.at.x + w, ty.at.y, 1.5, h),
            color: ty.color,
        })
    }

    // ---- finishing

    pub fn settle(&mut self) {
        self.commit_word();
        self.picked = None;
        self.picking = false;
        self.popped = false;
    }

    fn save(&mut self, copy_only: bool) -> Act {
        self.settle();
        self.busy = true;
        Act::Save { copy_only }
    }

    fn ocr(&mut self) -> Act {
        if !self.ocr_ready {
            return Act::Handled;
        }
        self.settle();
        Act::Ocr
    }

    fn pin(&mut self) -> Act {
        self.settle();
        self.busy = true;
        Act::Pin
    }

    // ---- keys

    pub fn key(&mut self, key: Key, mods: Mods, text: Option<&str>) -> Act {
        if self.busy {
            return Act::Handled;
        }
        if self.typing.is_some() && !mods.command {
            match key {
                Key::Escape => self.hide_word(),
                Key::Enter => self.commit_word(),
                Key::Backspace => {
                    if let Some(ty) = self.typing.as_mut() {
                        ty.text.pop();
                    }
                }
                Key::Tab | Key::BackTab | Key::Delete => {}
                Key::Left | Key::Right | Key::Up | Key::Down => {}
                Key::Space | Key::Char(_) => {
                    let typed = match (text, key) {
                        (Some(text), _) => text.to_owned(),
                        (None, Key::Space) => " ".to_owned(),
                        (None, Key::Char(c)) => c.to_string(),
                        _ => String::new(),
                    };
                    self.type_text(&typed);
                }
            }
            return Act::Handled;
        }
        let step = if mods.shift { 10.0 } else { 1.0 };
        match key {
            Key::Escape => {
                if self.picking {
                    self.picking = false;
                } else {
                    return Act::Cancel;
                }
            }
            Key::Enter => return self.save(false),
            Key::Char(c) if mods.command => match c.to_ascii_lowercase() {
                's' => return self.save(false),
                'c' => return self.save(true),
                'y' => self.redo(),
                'z' if mods.shift => self.redo(),
                'z' => self.undo(),
                'p' => return self.pin(),
                _ => return Act::Ignored,
            },
            _ if mods.command => return Act::Ignored,
            Key::Delete | Key::Backspace => self.remove(),
            Key::Left => return self.push_picked(-step, 0.0),
            Key::Right => return self.push_picked(step, 0.0),
            Key::Up => return self.push_picked(0.0, -step),
            Key::Down => return self.push_picked(0.0, step),
            Key::Char(c) => match c.to_ascii_lowercase() {
                c if Tool::from_key(c).is_some() => {
                    if let Some(t) = Tool::from_key(c) {
                        self.use_tool(t);
                    }
                }
                'o' => return self.ocr(),
                c @ '1'..='8' => self.tint(c as usize - '1' as usize),
                'i' => self.toggle_pick(),
                '[' => self.step_size(-1),
                ']' => self.step_size(1),
                _ => return Act::Ignored,
            },
            _ => return Act::Ignored,
        }
        Act::Handled
    }

    // ---- pointer

    pub fn cursor_for(&self, area: &Rect, p: Point) -> &'static str {
        if self.picking {
            return "crosshair";
        }
        if let Some(e) = mark::edge_at(area, p) {
            return e.cursor();
        }
        if !mark::inside(area, p) {
            return "crosshair";
        }
        match self.tool {
            Tool::Select if mark::mark_at(&self.history.marks, p).is_some() => "pointer",
            Tool::Select => "move",
            Tool::Text => "text",
            _ => "crosshair",
        }
    }

    pub fn press(&mut self, p: Point, area: Rect) {
        if self.busy {
            return;
        }
        self.commit_word();
        self.popped = false;
        self.preview = false;
        self.history.settle();
        if self.picking {
            return;
        }
        if let Some(e) = mark::edge_at(&area, p) {
            self.op = Some(Op::Resize { e, from: area, p });
            return;
        }
        if !mark::inside(&area, p) {
            self.picked = None;
            self.op = Some(Op::New { from: area, p });
            return;
        }
        let colour = self.colour();
        let w = self.tool.extent(self.sizes[self.tool.index()]);
        let mk = |tool: Tool, width: f64, shape: Shape| Mark {
            tool,
            color: colour,
            width,
            shape,
        };
        let live = match self.tool {
            Tool::Select => {
                self.picked = mark::mark_at(&self.history.marks, p);
                self.op = Some(if self.picked.is_some() {
                    Op::Mark { p }
                } else {
                    Op::Move { from: area, p }
                });
                return;
            }
            Tool::Text => {
                self.start_word(p);
                return;
            }
            Tool::Step => {
                let n = mark::next_step(&self.history.marks);
                self.history
                    .push(mk(Tool::Step, 0.0, Shape::Step { at: p, r: w, n }));
                return;
            }
            t @ (Tool::Pen | Tool::Highlighter) => mk(t, w, Shape::Path(vec![p])),
            Tool::Redact => Mark {
                tool: Tool::Redact,
                color: REDACT,
                width: 0.0,
                shape: Shape::Span(p, p),
            },
            t => mk(t, w, Shape::Span(p, p)),
        };
        self.live = Some(live);
        self.op = Some(Op::Draw);
    }

    pub fn drag(&mut self, p: Point, shift: bool, view: (f64, f64)) -> Option<Rect> {
        let (vw, vh) = view;
        match self.op? {
            Op::Resize { e, from, p: q } => {
                Some(mark::resize(&from, e, p.x - q.x, p.y - q.y, vw, vh))
            }
            Op::Move { from, p: q } => Some(mark::moved(&from, p.x - q.x, p.y - q.y, vw, vh)),
            Op::New { p: q, .. } => Some(Rect::from_points(q, p)),
            Op::Mark { p: q } => {
                self.nudge = Point::new(p.x - q.x, p.y - q.y);
                None
            }
            Op::Draw => {
                if let Some(l) = self.live.as_mut() {
                    match &mut l.shape {
                        Shape::Path(pts) => pts.push(p),
                        Shape::Span(a, b) => {
                            *b = if shift && l.tool != Tool::Blur {
                                let square =
                                    matches!(l.tool, Tool::Rect | Tool::Ellipse | Tool::Redact);
                                mark::snap(*a, p, square)
                            } else {
                                p
                            };
                        }
                        _ => {}
                    }
                }
                None
            }
        }
    }

    pub fn release(&mut self, area: Rect) -> Option<Rect> {
        let op = self.op.take();
        let live = self.live.take();
        let nudge = std::mem::take(&mut self.nudge);
        match op {
            Some(Op::New { from, .. }) if area.w < 4.0 || area.h < 4.0 => return Some(from),
            Some(Op::Mark { .. }) if nudge.x != 0.0 || nudge.y != 0.0 => {
                if let Some(i) = self.picked
                    && let Some(m) = self.history.marks.get(i)
                {
                    let m = m.shifted(nudge.x, nudge.y);
                    self.history.replace(i, m);
                }
            }
            Some(Op::Draw) => {
                if let Some(l) = live
                    && l.worth_keeping()
                {
                    self.history.push(l);
                }
            }
            _ => {}
        }
        None
    }

    // ---- what to draw

    pub fn shown(&self) -> Vec<Mark> {
        let nudged = self.nudge.x != 0.0 || self.nudge.y != 0.0;
        let mut marks: Vec<Mark> = self
            .history
            .marks
            .iter()
            .enumerate()
            .map(|(i, m)| {
                if Some(i) == self.picked && nudged {
                    m.shifted(self.nudge.x, self.nudge.y)
                } else {
                    m.clone()
                }
            })
            .chain(self.live.clone())
            .collect();
        if let Some(ty) = self.typing.as_ref().filter(|ty| !ty.text.is_empty()) {
            marks.push(Mark {
                tool: Tool::Text,
                color: ty.color,
                width: 0.0,
                shape: Shape::Text {
                    at: ty.at,
                    text: ty.text.clone(),
                    size: ty.size,
                    w: 0.0,
                    h: 0.0,
                },
            });
        }
        marks
    }

    pub fn sample(&self, area: &Rect, mouse: Point) -> Option<Mark> {
        if !self.preview || self.typing.is_some() || self.sized().is_some() || self.live.is_some() {
            return None;
        }
        let at = Some(mouse)
            .filter(|p| mark::inside(area, *p))
            .unwrap_or(Point::new(area.x + area.w / 2.0, area.y + area.h / 2.0));
        let n = mark::next_step(&self.history.marks);
        mark::sample(
            self.tool,
            self.colour(),
            self.sizes[self.tool.index()],
            at,
            n,
        )
    }

    pub fn picked_bounds(&self) -> Option<Rect> {
        if self.tool != Tool::Select {
            return None;
        }
        let m = self.picked.and_then(|i| self.history.marks.get(i))?;
        Some(m.bounds().translate(self.nudge.x, self.nudge.y))
    }
}

pub const TEXT_SIZES: [f64; 3] = FONTS;

#[cfg(test)]
mod tests {
    use super::*;

    const FONTS: Fonts = Fonts {
        text: include_bytes!("../../../../assets/fonts/Inter-SemiBold.ttf"),
        digits: include_bytes!("../../../../assets/fonts/Inter-Bold.ttf"),
    };

    fn c(r: f32, g: f32, b: f32) -> Color {
        Color { r, g, b, a: 1.0 }
    }

    fn editing() -> Editing {
        Editing::new(Setup {
            inks: vec![c(1.0, 0.0, 0.0), c(0.0, 1.0, 0.0), c(0.0, 0.0, 1.0)],
            strokes: vec![2.0, 4.0, 8.0],
            bright: c(1.0, 1.0, 1.0),
            ocr: true,
            sizes: None,
            fonts: FONTS,
        })
    }

    const AREA: Rect = Rect {
        x: 100.0,
        y: 100.0,
        w: 400.0,
        h: 300.0,
    };
    const VIEW: (f64, f64) = (1000.0, 800.0);
    const NONE: Mods = Mods {
        command: false,
        shift: false,
    };
    const CMD: Mods = Mods {
        command: true,
        shift: false,
    };

    fn stroke(e: &mut Editing, from: (f64, f64), to: (f64, f64), shift: bool) -> Option<Rect> {
        e.press(Point::new(from.0, from.1), AREA);
        let moved = e.drag(Point::new(to.0, to.1), shift, VIEW);
        let area = moved.unwrap_or(AREA);
        e.release(area).or(moved)
    }

    #[test]
    fn a_pen_drag_adds_one_mark_and_undo_removes_it() {
        let mut e = editing();
        assert_eq!(e.tool(), Tool::Pen);
        assert_eq!(e.size(), 4.0);
        assert_eq!(stroke(&mut e, (150.0, 150.0), (250.0, 200.0), false), None);
        assert_eq!(e.marks().len(), 1);
        assert_eq!(e.marks()[0].color, c(1.0, 0.0, 0.0));
        assert_eq!(e.marks()[0].width, 4.0);
        assert!(e.view().can_undo && !e.view().can_redo);
        assert_eq!(e.key(Key::Char('z'), CMD, None), Act::Handled);
        assert!(e.marks().is_empty());
        let redo = Mods {
            command: true,
            shift: true,
        };
        assert_eq!(e.key(Key::Char('z'), redo, None), Act::Handled);
        assert_eq!(e.marks().len(), 1);
        e.press(Point::new(200.0, 200.0), AREA);
        e.release(AREA);
        assert_eq!(e.marks().len(), 1, "a click is not a stroke");
    }

    #[test]
    fn tool_keys_colours_and_sizes() {
        let mut e = editing();
        for tool in Tool::ALL {
            assert_eq!(e.key(Key::Char(tool.key()), NONE, None), Act::Handled);
            assert_eq!(e.tool(), tool);
        }
        assert_eq!(e.key(Key::Char('A'), NONE, None), Act::Handled);
        assert_eq!(e.tool(), Tool::Arrow);
        e.key(Key::Char('2'), NONE, None);
        assert_eq!(e.colour(), c(0.0, 1.0, 0.0));
        e.key(Key::Char('8'), NONE, None);
        assert_eq!(e.view().ink, 3);
        assert_eq!(
            e.colour(),
            c(1.0, 1.0, 1.0),
            "past the inks is the custom colour"
        );
        e.key(Key::Char(']'), NONE, None);
        assert_eq!(e.size(), 5.0);
        assert!(e.previewing());
        let tick = e.tick();
        assert!(e.sample(&AREA, Point::new(0.0, 0.0)).is_some());
        assert!(!e.end_flash(tick.wrapping_sub(1)));
        assert!(e.end_flash(tick));
        assert!(e.sample(&AREA, Point::new(0.0, 0.0)).is_none());
        e.command(Cmd::Size(0));
        assert_eq!(e.size(), 2.0);
        assert_eq!(e.sizes()[Tool::Arrow.index()], 2.0);
        assert_eq!(e.sizes()[Tool::Pen.index()], 4.0);
        assert_eq!(e.key(Key::Char('q'), NONE, None), Act::Ignored);
        assert_eq!(e.key(Key::Char('q'), CMD, None), Act::Ignored);
    }

    #[test]
    fn shift_snaps_shapes_but_not_blur() {
        let mut e = editing();
        e.command(Cmd::Tool(Tool::Rect));
        stroke(&mut e, (200.0, 200.0), (260.0, 230.0), true);
        assert_eq!(
            e.marks()[0].shape,
            Shape::Span(Point::new(200.0, 200.0), Point::new(260.0, 260.0))
        );
        e.command(Cmd::Tool(Tool::Blur));
        stroke(&mut e, (200.0, 200.0), (260.0, 230.0), true);
        assert_eq!(
            e.marks()[1].shape,
            Shape::Span(Point::new(200.0, 200.0), Point::new(260.0, 230.0))
        );
        e.command(Cmd::Tool(Tool::Redact));
        stroke(&mut e, (300.0, 300.0), (350.0, 340.0), false);
        assert_eq!(e.marks()[2].color, REDACT);
    }

    #[test]
    fn steps_count_up() {
        let mut e = editing();
        e.command(Cmd::Tool(Tool::Step));
        for x in [150.0, 200.0, 250.0] {
            e.press(Point::new(x, 150.0), AREA);
            e.release(AREA);
        }
        let numbers: Vec<u32> = e
            .marks()
            .iter()
            .filter_map(|m| match m.shape {
                Shape::Step { n, .. } => Some(n),
                _ => None,
            })
            .collect();
        assert_eq!(numbers, [1, 2, 3]);
    }

    #[test]
    fn typing_makes_a_text_mark() {
        let mut e = editing();
        e.command(Cmd::Tool(Tool::Text));
        assert_eq!(e.cursor_for(&AREA, Point::new(200.0, 200.0)), "text");
        e.press(Point::new(200.0, 200.0), AREA);
        assert!(e.typing().is_some());
        assert!(e.entry().is_some());
        assert_eq!(e.key(Key::Char('p'), NONE, Some("P")), Act::Handled);
        assert_eq!(e.key(Key::Char('s'), NONE, Some("ş")), Act::Handled);
        assert_eq!(e.key(Key::Space, NONE, Some(" ")), Act::Handled);
        assert_eq!(e.key(Key::Char('x'), NONE, None), Act::Handled);
        assert_eq!(
            e.tool(),
            Tool::Text,
            "letters do not switch tools while typing"
        );
        assert_eq!(e.key(Key::Backspace, NONE, None), Act::Handled);
        assert_eq!(e.typing().map(|t| t.text.as_str()), Some("Pş "));
        assert_eq!(e.shown().len(), 1, "the word is drawn while it is typed");
        assert!(e.marks().is_empty());
        assert_eq!(e.key(Key::Enter, NONE, None), Act::Handled);
        assert!(e.typing().is_none());
        let Shape::Text {
            text, size, w, h, ..
        } = &e.marks()[0].shape
        else {
            panic!("expected a text mark");
        };
        assert_eq!(text, "Pş ");
        assert_eq!(*size, TEXT_SIZES[1]);
        assert!(*w > 10.0 && *h > 20.0);
        e.press(Point::new(300.0, 200.0), AREA);
        e.type_text("x");
        assert_eq!(e.key(Key::Escape, NONE, None), Act::Handled);
        assert!(e.typing().is_none());
        assert_eq!(e.marks().len(), 1, "escape drops the word, not the editor");
        e.press(Point::new(300.0, 200.0), AREA);
        e.type_text("kept");
        assert_eq!(
            e.key(Key::Char('s'), CMD, None),
            Act::Save { copy_only: false }
        );
        assert_eq!(e.marks().len(), 2, "saving commits the open word");
    }

    #[test]
    fn select_moves_nudges_recolours_and_deletes() {
        let mut e = editing();
        e.command(Cmd::Tool(Tool::Line));
        stroke(&mut e, (150.0, 150.0), (250.0, 150.0), false);
        e.command(Cmd::Tool(Tool::Select));
        assert_eq!(e.cursor_for(&AREA, Point::new(200.0, 151.0)), "pointer");
        assert_eq!(e.cursor_for(&AREA, Point::new(300.0, 300.0)), "move");
        assert_eq!(e.cursor_for(&AREA, Point::new(100.0, 100.0)), "nwse-resize");
        assert_eq!(e.cursor_for(&AREA, Point::new(50.0, 50.0)), "crosshair");
        e.press(Point::new(200.0, 151.0), AREA);
        assert_eq!(e.drag(Point::new(210.0, 171.0), false, VIEW), None);
        assert_eq!(e.picked_bounds(), Some(Rect::new(158.0, 168.0, 104.0, 4.0)));
        e.release(AREA);
        assert_eq!(
            e.marks()[0].shape,
            Shape::Span(Point::new(160.0, 170.0), Point::new(260.0, 170.0))
        );
        assert_eq!(e.key(Key::Right, NONE, None), Act::Handled);
        let big = Mods {
            command: false,
            shift: true,
        };
        assert_eq!(e.key(Key::Up, big, None), Act::Handled);
        assert_eq!(
            e.marks()[0].shape,
            Shape::Span(Point::new(161.0, 160.0), Point::new(261.0, 160.0))
        );
        e.key(Key::Char('3'), NONE, None);
        assert_eq!(e.marks()[0].color, c(0.0, 0.0, 1.0));
        e.key(Key::Char(']'), NONE, None);
        assert_eq!(e.marks()[0].width, 5.0);
        assert_eq!(e.key(Key::Delete, NONE, None), Act::Handled);
        assert!(e.marks().is_empty());
        assert_eq!(e.key(Key::Left, NONE, None), Act::Ignored);
    }

    #[test]
    fn the_selection_can_be_resized_moved_and_redrawn() {
        let mut e = editing();
        assert_eq!(
            stroke(&mut e, (500.0, 400.0), (550.0, 450.0), false),
            Some(Rect::new(100.0, 100.0, 450.0, 350.0))
        );
        e.command(Cmd::Tool(Tool::Select));
        assert_eq!(
            stroke(&mut e, (300.0, 300.0), (320.0, 310.0), false),
            Some(Rect::new(120.0, 110.0, 400.0, 300.0))
        );
        assert_eq!(
            stroke(&mut e, (600.0, 500.0), (700.0, 600.0), false),
            Some(Rect::new(600.0, 500.0, 100.0, 100.0))
        );
        e.press(Point::new(600.0, 500.0), AREA);
        let tiny = e.drag(Point::new(601.0, 501.0), false, VIEW).unwrap();
        assert_eq!(
            e.release(tiny),
            Some(AREA),
            "a click outside keeps the selection"
        );
        assert!(e.marks().is_empty());
    }

    #[test]
    fn picking_takes_the_colour_under_the_pointer() {
        let mut e = editing();
        e.key(Key::Char('i'), NONE, None);
        assert!(e.picking());
        assert_eq!(e.cursor_for(&AREA, Point::new(200.0, 200.0)), "crosshair");
        e.press(Point::new(200.0, 200.0), AREA);
        assert!(!e.dragging());
        e.pick(c(0.5, 0.25, 0.0));
        assert!(!e.picking());
        assert_eq!(e.colour(), c(0.5, 0.25, 0.0));
        assert_eq!(e.view().ink, 3);
        e.key(Key::Char('i'), NONE, None);
        assert_eq!(e.key(Key::Escape, NONE, None), Act::Handled);
        assert!(!e.picking());
        assert_eq!(e.key(Key::Escape, NONE, None), Act::Cancel);
    }

    #[test]
    fn finishing_actions_lock_the_editor() {
        let mut e = editing();
        assert_eq!(e.key(Key::Char('o'), NONE, None), Act::Ocr);
        assert!(!e.busy());
        assert_eq!(e.command(Cmd::Copy), Act::Save { copy_only: true });
        assert!(e.busy());
        assert_eq!(e.key(Key::Escape, NONE, None), Act::Handled);
        assert_eq!(e.command(Cmd::Cancel), Act::Handled);
        e.press(Point::new(200.0, 200.0), AREA);
        assert!(!e.dragging());
        e.set_busy(false);
        assert_eq!(e.key(Key::Char('p'), CMD, None), Act::Pin);
        e.set_busy(false);
        assert_eq!(
            e.key(Key::Enter, NONE, None),
            Act::Save { copy_only: false }
        );
        let mut plain = Editing::new(Setup {
            inks: Vec::new(),
            strokes: Vec::new(),
            bright: c(1.0, 1.0, 1.0),
            ocr: false,
            sizes: None,
            fonts: FONTS,
        });
        assert_eq!(plain.key(Key::Char('o'), NONE, None), Act::Handled);
        assert_eq!(plain.size(), 4.0);
    }
}
