use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::process::ExitCode;
use std::rc::{Rc, Weak};
use std::sync::OnceLock;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, anyhow, bail};
use gpui::{
    ActivationPolicy, AnyWindowHandle, App, AppContext, AsyncApp, Entity, QuitMode,
    SystemNotification, WindowAppearance, WindowHandle,
};
use image::RgbaImage;
use screepy_core::capture::desk;
use screepy_core::capture::pixels::{self, Bgra};
use screepy_core::capture::{self, OutputInfo};
use screepy_core::clipboard::{self, Clip, Ledger, Restore};
use screepy_core::config::{Config, file};
use screepy_core::editor::mark::Mark;
use screepy_core::editor::model::{Setup as EditorSetup, Sizes};
use screepy_core::editor::raster;
use screepy_core::geom::{PixelRect, Point, Rect};
use screepy_core::history::panel::MenuCmd as HistoryCmd;
use screepy_core::i18n::{self, Strings};
use screepy_core::ipc::{self, Command, Reply};
use screepy_core::keys::{Shortcut, Slot};
use screepy_core::ocr::{model, vision};
use screepy_core::overlay::{Model, Outcome, Plan, Prefs, Setup};
use screepy_core::pins::load;
use screepy_core::pins::model::{Cmd as PinCmd, Pin};
use screepy_core::result_card::{self, thumb};
use screepy_core::service::{self, Step};
use screepy_core::shot::{Area, Kind, Mode, ResultKind, ShotResult};
use screepy_core::takeover::{self, Owner, Stage};
use screepy_core::theme::Theme;
use screepy_core::window::{self, Delivered, Request as WindowRequest};
use screepy_core::{deliver, files, notify};

use crate::focus;
use crate::menu::{self, MenuAction, Running};
use crate::platform::host::{Frame, Host, KEYBOARD_URL, MenuEntry, MicAccess, PRIVACY_URL, Sys};
use crate::platform::{launch, signals};
use crate::ui::assets::Assets;
use crate::ui::card::{self, CardAct, CardView};
use crate::ui::overlay::{self, Done, Pointer, Shared, Shot, SurfaceView};
use crate::ui::permission::{self, Choice};
use crate::ui::pin::{self, PinEvent, PinView};
use crate::ui::shortcuts::{self as shortcut_window, Action as ShortcutAction, ShortcutsView};
use crate::ui::style::{SYSTEM_FONT, SYSTEM_MONO, pick_font};
use crate::ui::{self, panel};

mod history;
mod record;
mod scroll;
mod windows;

pub use scroll::ScrollEvent;

// ---- events

pub enum Event {
    Ipc(Command, mpsc::Sender<Reply>),
    HotKey(u32),
    Menu(u32),
    ConfigChanged,
    SpaceChanged,
    DragEnded(bool),
    RecordEnded,
    Scroll(u64, ScrollEvent),
    Quit,
}

static EVENTS: OnceLock<async_channel::Sender<Event>> = OnceLock::new();

const QUIT_DELAY: Duration = Duration::from_millis(80);
const QUIT_AFTER_NOTICE: Duration = Duration::from_millis(600);
const ANSWER_PATIENCE: Duration = Duration::from_secs(10);
const NO_PERMISSION: &str = "the Screen Recording permission is missing; allow Screepy in \
System Settings > Privacy & Security > Screen & System Audio Recording, then start it again";

fn post(event: Event) {
    if let Some(events) = EVENTS.get() {
        let _ = events.try_send(event);
    }
}

fn on_hot_key(id: u32) {
    post(Event::HotKey(id));
}

fn on_menu(id: u32) {
    post(Event::Menu(id));
}

fn on_space() {
    post(Event::SpaceChanged);
}

fn on_drag_end(dropped: bool) {
    post(Event::DragEnded(dropped));
}

fn answer(cmd: Command) -> Reply {
    if matches!(cmd, Command::Ping) {
        return Reply::ok();
    }
    let (tx, rx) = mpsc::channel();
    post(Event::Ipc(cmd, tx));
    rx.recv_timeout(ANSWER_PATIENCE)
        .unwrap_or_else(|_| Reply::err("the daemon did not answer"))
}

// ---- capture jobs

struct Grabbed {
    frames: Vec<Frame>,
    windows: Vec<desk::WindowInfo>,
    pointer: Option<Point>,
}

fn grab() -> Result<Grabbed> {
    Ok(Grabbed {
        frames: Sys::capture()?,
        windows: Sys::windows(),
        pointer: Sys::pointer(),
    })
}

fn parts(frames: &[Frame]) -> Result<Vec<(&OutputInfo, Bgra<'_>)>> {
    frames
        .iter()
        .map(|f| {
            Bgra::new(f.width, f.height, &f.bgra)
                .map(|pixels| (&f.output, pixels))
                .context("the captured frame has the wrong size")
        })
        .collect()
}

fn grab_screen(all: bool) -> Result<RgbaImage> {
    let frames = Sys::capture()?;
    let parts = parts(&frames)?;
    if all {
        return pixels::desktop(&parts, None).context("no display to capture");
    }
    let outputs: Vec<OutputInfo> = frames.iter().map(|f| f.output.clone()).collect();
    let focused = desk::focused(&outputs, Sys::pointer());
    parts
        .get(focused)
        .and_then(|(_, frame)| frame.to_rgba())
        .context("no display to capture")
}

fn grab_crop(scale: Option<f64>, crop: PixelRect) -> Result<RgbaImage> {
    let frames = Sys::capture()?;
    pixels::crop_desktop(&parts(&frames)?, scale, crop)
        .context("the selection is outside the screen")
}

// ---- daemon

type FontChoice = ((String, String), (String, String));

#[derive(Default)]
struct Edit {
    page: Rect,
    marks: Vec<Mark>,
    copy_only: bool,
    what: String,
    area: Option<Area>,
}

impl Edit {
    fn of(plan: Plan) -> Edit {
        Edit {
            page: plan.rect,
            marks: plan.marks,
            copy_only: plan.copy_only,
            what: plan.what,
            area: Some(plan.area),
        }
    }
}

struct CardSlot {
    handle: WindowHandle<CardView>,
    number: Option<isize>,
    result: ShotResult,
}

impl CardSlot {
    fn close(&self, cx: &mut App) {
        if let Some(number) = self.number {
            Sys::retire(number);
        }
        let _ = self
            .handle
            .update(cx, |_, window, _| window.remove_window());
        windows::release_later(cx);
    }
}

struct Spot {
    display: gpui::DisplayId,
    visible: gpui::Bounds<gpui::Pixels>,
    scale: f64,
    name: String,
    screen: Rect,
}

struct PinSlot {
    uid: u64,
    handle: WindowHandle<PinView>,
    number: Option<isize>,
    path: PathBuf,
}

impl PinSlot {
    fn close(&self, cx: &mut App) {
        if deliver::is_pin_scratch(&self.path, &files::runtime_dir()) {
            let _ = std::fs::remove_file(&self.path);
        }
        if let Some(number) = self.number {
            Sys::retire(number);
        }
        let _ = self
            .handle
            .update(cx, |_, window, _| window.remove_window());
        windows::release_later(cx);
    }
}

const PIN_WATCH: Duration = Duration::from_millis(80);
const CARD_WATCH: Duration = Duration::from_millis(200);
const PIN_SETTLE: Duration = Duration::from_millis(60);

const FOCUS_CHECK: Duration = Duration::from_millis(300);
const SPACE_GRACE: Duration = Duration::from_millis(400);
const SHORTCUTS_WATCH: Duration = Duration::from_secs(1);
const SHORTCUTS_OFFERED: &str = "shortcuts-offered";

struct Session {
    shared: Entity<Shared>,
    windows: Vec<AnyWindowHandle>,
    numbers: Vec<isize>,
    previous: Option<i32>,
    opened: Instant,
    left_space: Cell<bool>,
}

fn own_pid() -> i32 {
    i32::try_from(std::process::id()).unwrap_or(-1)
}

impl Session {
    fn close(&self, cx: &mut App) {
        close(&self.windows, &self.numbers, cx);
        let (previous, left_space) = (self.previous, self.left_space.get());
        // Outside the App borrow: AppKit tells GPUI's windows about the change at once.
        cx.spawn(async move |_| {
            match focus::after(previous, Sys::frontmost(), own_pid(), left_space) {
                focus::Move::Keep => {}
                focus::Move::Release => Sys::resign_focus(),
                focus::Move::Return(pid) => {
                    if !Sys::hand_focus(pid) {
                        screepy_core::log_warn!(
                            "the application that was in front did not take focus back"
                        );
                        Sys::resign_focus();
                    }
                }
            }
        })
        .detach();
    }
}

pub struct Daemon {
    t: &'static Strings,
    config: RefCell<Config>,
    theme: RefCell<Rc<Theme>>,
    prefs: Cell<Prefs>,
    session: RefCell<Option<Session>>,
    freezing: Cell<bool>,
    freeze_gen: Cell<u64>,
    pending_mode: Cell<Option<Mode>>,
    pending_kind: Cell<Kind>,
    countdown: Cell<u64>,
    permission: RefCell<Option<AnyWindowHandle>>,
    permission_opening: Cell<bool>,
    shortcuts: RefCell<Option<WindowHandle<ShortcutsView>>>,
    shortcuts_opening: Cell<bool>,
    fonts: RefCell<Option<FontChoice>>,
    sizes: Cell<Option<Sizes>>,
    clip: RefCell<Ledger>,
    card: RefCell<Option<CardSlot>>,
    card_gen: Cell<u64>,
    pins: RefCell<Vec<PinSlot>>,
    pin_serial: Cell<u64>,
    menu_pin: Cell<Option<u64>>,
    notices: Cell<u64>,
    watching: Cell<bool>,
    rec: RefCell<Option<record::Rec>>,
    rec_gen: Cell<u64>,
    scroll: RefCell<Option<scroll::Scroll>>,
    scroll_gen: Cell<u64>,
    history: history::History,
}

fn system_dark(cx: &App) -> bool {
    matches!(
        cx.window_appearance(),
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    )
}

impl Daemon {
    fn new(cx: &App) -> Rc<Daemon> {
        let config = Config::load_noting_unknown();
        let theme = Theme::resolve(&config, system_dark(cx));
        for key in &theme.ignored {
            screepy_core::log_warn!("ignoring theme override {key}");
        }
        let prefs = Prefs {
            delay: 0,
            audio: config.video.audio,
            mic: config.video.mic,
        };
        Rc::new(Daemon {
            t: i18n::t(),
            config: RefCell::new(config),
            theme: RefCell::new(Rc::new(theme)),
            prefs: Cell::new(prefs),
            session: RefCell::new(None),
            freezing: Cell::new(false),
            freeze_gen: Cell::new(0),
            pending_mode: Cell::new(None),
            pending_kind: Cell::new(Kind::Photo),
            countdown: Cell::new(0),
            permission: RefCell::new(None),
            permission_opening: Cell::new(false),
            shortcuts: RefCell::new(None),
            shortcuts_opening: Cell::new(false),
            fonts: RefCell::new(None),
            sizes: Cell::new(None),
            clip: RefCell::new(Ledger::default()),
            card: RefCell::new(None),
            card_gen: Cell::new(0),
            pins: RefCell::new(Vec::new()),
            pin_serial: Cell::new(0),
            menu_pin: Cell::new(None),
            notices: Cell::new(0),
            watching: Cell::new(false),
            rec: RefCell::new(None),
            rec_gen: Cell::new(0),
            scroll: RefCell::new(None),
            scroll_gen: Cell::new(0),
            history: history::History::new(),
        })
    }

    fn resolve_theme(&self, cx: &App) -> Theme {
        let mut theme = Theme::resolve(&self.config.borrow(), system_dark(cx));
        let wanted = (theme.family.clone(), theme.mono.clone());
        let mut fonts = self.fonts.borrow_mut();
        if fonts.as_ref().map(|(asked, _)| asked) != Some(&wanted) {
            let installed = cx.text_system().all_font_names();
            let found = (
                pick_font(&installed, &wanted.0, SYSTEM_FONT),
                pick_font(&installed, &wanted.1, SYSTEM_MONO),
            );
            *fonts = Some((wanted, found));
        }
        if let Some((_, (family, mono))) = fonts.as_ref() {
            theme.family.clone_from(family);
            theme.mono.clone_from(mono);
        }
        theme
    }

    fn refresh_theme(&self, cx: &App) -> Rc<Theme> {
        let theme = Rc::new(self.resolve_theme(cx));
        self.theme.replace(theme.clone());
        theme
    }

    // ---- notifications

    fn notify(&self, title: &str, body: &str, cx: &App) {
        let serial = self.notices.get() + 1;
        self.notices.set(serial);
        screepy_core::log_info!("notification {serial}: {title}");
        cx.show_system_notification(SystemNotification {
            tag: format!("screepy-{}-{serial}", std::process::id()).into(),
            title: title.to_owned().into(),
            body: body.to_owned().into(),
            actions: Vec::new(),
        });
    }

    fn fail(&self, title: &str, error: &anyhow::Error, cx: &App) {
        let body = notify::failure(error);
        self.notify(title, &body, cx);
    }

    // ---- shortcuts and the menu bar

    fn apply_keys(&self, cx: &App) {
        let keys = self.config.borrow().keys.clone();
        let owners = self.shortcut_owners();
        for slot in Slot::ALL {
            let shortcut = Shortcut::parse(keys.get(slot))
                .ok()
                .flatten()
                .filter(|_| slot != Slot::History || self.history_on());
            if let Some(s) = &shortcut
                && s.system_owned()
            {
                let row = takeover::ROWS.iter().position(|r| r.shortcut() == *s);
                if row.is_none_or(|i| owners[i] == Owner::Mac) {
                    screepy_core::log_warn!(
                        "{} = {s} is also a macOS screenshot shortcut; macOS answers it first",
                        slot.key()
                    );
                    self.notify(self.t.app, &(self.t.mac.keys_mac_again)(&s.symbols()), cx);
                }
            }
            if let Err(e) = Sys::set_hotkey(slot.id(), shortcut.as_ref()) {
                let symbols = shortcut.as_ref().map(Shortcut::symbols).unwrap_or_default();
                screepy_core::log_warn!("{}: {e:#}", slot.key());
                self.notify(self.t.app, &(self.t.mac.key_taken)(&symbols), cx);
            }
        }
        self.refresh_menu();
    }

    fn refresh_menu(&self) {
        let keys = self.config.borrow().keys.clone();
        let running = if self.recording() {
            Running::Recording
        } else if self.scrolling() {
            Running::Scrolling
        } else {
            Running::Nothing
        };
        let config = self.config.borrow();
        let offers = |kind: Kind| config.offers(kind);
        let shown = menu::Shown {
            running,
            offers: &offers,
            login: Sys::login_item().starts(),
            history: self.history_on(),
            version: ipc::VERSION,
        };
        let entries = menu::entries(self.t, &keys, &shown);
        if let Err(e) = Sys::status_item(&entries, self.t.app, on_menu) {
            screepy_core::log_warn!("cannot show the menu bar item: {e:#}");
        }
    }

    fn reload(&self, cx: &mut App) -> Result<()> {
        let config = Config::try_load_noting_unknown()?;
        let mut prefs = self.prefs.get();
        {
            let old = self.config.borrow();
            if config.video.audio != old.video.audio {
                prefs.audio = config.video.audio;
            }
            if config.video.mic != old.video.mic {
                prefs.mic = config.video.mic;
            }
            if config.delay.choices != old.delay.choices {
                prefs.delay = 0;
            }
        }
        self.prefs.set(prefs);
        self.config.replace(config);
        for key in &self.refresh_theme(cx).ignored {
            screepy_core::log_warn!("ignoring theme override {key}");
        }
        self.apply_keys(cx);
        self.restyle_rec(cx);
        Ok(())
    }

    fn reconfigure(self: &Rc<Self>, cx: &mut App) -> Result<()> {
        self.reload(cx)?;
        self.history_reconfigured(cx);
        Ok(())
    }

    // ---- permission

    fn allowed(self: &Rc<Self>, cx: &mut App) -> bool {
        if Sys::screen_access() {
            return true;
        }
        self.ask_permission(cx);
        false
    }

    fn ask_permission(self: &Rc<Self>, cx: &mut App) {
        cx.activate(true);
        if let Some(open) = *self.permission.borrow() {
            let shown = open.update(cx, |_, window, _| window.activate_window());
            if shown.is_ok() {
                return;
            }
        }
        if self.permission_opening.replace(true) {
            return;
        }
        Sys::request_screen_access();
        let weak = Rc::downgrade(self);
        let on_choice: permission::OnChoice = Rc::new(move |choice, window, cx| match choice {
            Choice::Settings => cx.open_url(PRIVACY_URL),
            Choice::Quit => post(Event::Quit),
            Choice::Retry => {
                if Sys::screen_access() {
                    window.remove_window();
                    if let Some(this) = weak.upgrade() {
                        this.permission.replace(None);
                    }
                    cx.background_executor()
                        .spawn(async { Sys::prepare_capture() })
                        .detach();
                }
            }
        });
        let opening = permission::open(self.refresh_theme(cx), self.t, on_choice, cx);
        let this = self.clone();
        cx.spawn(async move |_| {
            let opened = opening.await;
            this.permission_opening.set(false);
            match opened {
                Ok(handle) => {
                    this.permission.replace(Some(handle));
                }
                Err(e) => screepy_core::log_error!("cannot open the permission window: {e:#}"),
            }
        })
        .detach();
    }

    // ---- macOS screenshot shortcuts

    fn shortcut_owners(&self) -> [Owner; 3] {
        let found = Sys::screenshot_shortcuts();
        let entry = |id: u32| found.iter().find(|(i, _)| *i == id).map(|(_, e)| *e);
        takeover::owners(entry, &self.config.borrow().keys)
    }

    fn offer_shortcuts(self: &Rc<Self>, cx: &mut App) {
        let Some(marker) = files::data_dir().map(|d| d.join(SHORTCUTS_OFFERED)) else {
            return;
        };
        if marker.exists() || takeover::stage(&self.shortcut_owners()) == Stage::Taken {
            return;
        }
        let written = marker
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&marker, b""));
        if let Err(e) = written {
            screepy_core::log_warn!("cannot write {}: {e}", marker.display());
        }
        self.show_shortcuts(cx);
    }

    fn show_shortcuts(self: &Rc<Self>, cx: &mut App) {
        cx.activate(true);
        if let Some(open) = *self.shortcuts.borrow() {
            let shown = open.update(cx, |_, window, _| window.activate_window());
            if shown.is_ok() {
                return;
            }
        }
        if self.shortcuts_opening.replace(true) {
            return;
        }
        let weak = Rc::downgrade(self);
        let on_action: shortcut_window::OnAction =
            Rc::new(move |action, window, cx| match action {
                ShortcutAction::OpenSettings => cx.open_url(KEYBOARD_URL),
                ShortcutAction::Assign => {
                    if let Some(this) = weak.upgrade() {
                        this.assign_shortcuts(cx);
                    }
                }
                ShortcutAction::Later | ShortcutAction::Done => window.remove_window(),
            });
        let opening = shortcut_window::open(
            self.refresh_theme(cx),
            self.t,
            self.shortcut_owners(),
            on_action,
            cx,
        );
        let this = self.clone();
        cx.spawn(async move |cx| {
            let opened = opening.await;
            this.shortcuts_opening.set(false);
            let handle = match opened {
                Ok(handle) => handle,
                Err(e) => {
                    screepy_core::log_error!("cannot open the shortcuts window: {e:#}");
                    return;
                }
            };
            this.shortcuts.replace(Some(handle));
            loop {
                cx.background_executor().timer(SHORTCUTS_WATCH).await;
                let owners = this.shortcut_owners();
                let shown = cx.update(|cx| handle.update(cx, |view, _, cx| view.show(owners, cx)));
                if shown.is_err() {
                    this.shortcuts.replace(None);
                    return;
                }
            }
        })
        .detach();
    }

    fn assign_shortcuts(&self, cx: &mut App) {
        let path = Config::path();
        let written = file::ensure(&path, self.t.pictures_dir, self.t.videos_dir)
            .and_then(|_| file::read_optional(&path))
            .and_then(|text| {
                takeover::write_keys(&text.unwrap_or_default(), &takeover::assignments())
            })
            .and_then(|text| files::write_atomic(&path, text.as_bytes()));
        if let Err(e) = written {
            screepy_core::log_error!("cannot give the screenshot shortcuts to Screepy: {e:#}");
            self.fail(self.t.mac.keys_failed, &e, cx);
            return;
        }
        screepy_core::log_info!("the macOS screenshot shortcuts now belong to Screepy");
        if let Err(e) = self.reload(cx) {
            screepy_core::log_error!("{e:#}");
        }
        let owners = self.shortcut_owners();
        if let Some(handle) = *self.shortcuts.borrow() {
            let _ = handle.update(cx, |view, _, cx| view.show(owners, cx));
        }
    }

    // ---- overlay

    fn open(self: &Rc<Self>, kind: Kind, mode: Option<Mode>, cx: &mut App) -> Reply {
        if self.recording() {
            self.stop_rec(cx);
            return Reply::ok();
        }
        if self.scrolling() {
            self.finish_scroll(cx);
            return Reply::ok();
        }
        let open = self.session.borrow().as_ref().map(|s| s.shared.clone());
        if let Some(shared) = open {
            if let Some(mode) = mode {
                overlay::apply(&shared, cx, |m, _| {
                    m.set_mode(mode);
                    Outcome::Handled
                });
            }
            return Reply::ok();
        }
        if self.freezing.get() {
            if mode.is_some() {
                self.pending_mode.set(mode);
            }
            return Reply::ok();
        }
        if !self.config.borrow().offers(kind) {
            if let Some(switch) = Config::switch(kind) {
                screepy_core::log_info!("{switch} is false, so the overlay stays closed");
            }
            return Reply::err(self.t.kind_off(kind));
        }
        self.pending_kind.set(kind);
        if !self.allowed(cx) {
            return Reply::err(NO_PERMISSION);
        }
        self.note_source();
        self.drop_history(cx);
        self.hide_card(cx);
        let started = Instant::now();
        self.pending_mode.set(mode);
        self.freezing.set(true);
        let ticket = self.freeze_gen.get();
        let this = self.clone();
        cx.spawn(async move |cx| {
            this.settle(cx).await;
            let job = cx.background_executor().spawn(async { grab() }).await;
            cx.update(|cx| this.reveal_pins(cx));
            this.freezing.set(false);
            let mode = this.pending_mode.take();
            if this.freeze_gen.get() != ticket {
                return;
            }
            let shown = match job {
                Ok(grabbed) => this.show(grabbed, mode, started, cx).await,
                Err(e) => Err(e),
            };
            if let Err(e) = shown {
                cx.update(|cx| this.fail(this.t.failed, &e, cx));
            }
        })
        .detach();
        Reply::ok()
    }

    async fn show(
        self: &Rc<Self>,
        grabbed: Grabbed,
        mode: Option<Mode>,
        started: Instant,
        cx: &mut AsyncApp,
    ) -> Result<()> {
        let captured = started.elapsed();
        let displays = cx.update(|cx| {
            cx.displays()
                .iter()
                .map(|d| (d.id(), d.bounds()))
                .collect::<Vec<_>>()
        });
        let mut shots = Vec::new();
        let mut outputs = Vec::new();
        let mut targets = Vec::new();
        for frame in grabbed.frames {
            let found = displays
                .iter()
                .find(|(id, _)| u64::from(*id) == u64::from(frame.display));
            let Some((id, bounds)) = found else {
                screepy_core::log_warn!("display {} has no window target", frame.display);
                continue;
            };
            outputs.push((frame.output.clone(), (frame.width, frame.height)));
            shots.push(Shot::new(
                frame.display,
                frame.width,
                frame.height,
                frame.bgra,
            )?);
            targets.push((*id, *bounds));
        }
        if shots.is_empty() {
            bail!("no display to show the overlay on");
        }
        let infos: Vec<OutputInfo> = outputs.iter().map(|(o, _)| o.clone()).collect();
        let desktop = capture::bounds(infos.iter());
        let own = i32::try_from(std::process::id()).unwrap_or(-1);
        let windows = desk::window_rects(&grabbed.windows, own, &desktop);
        let home = desk::focused(&infos, grabbed.pointer);
        let (prefs, delays, ocr, kinds) = {
            let config = self.config.borrow();
            let kinds: Vec<Kind> = Kind::ALL
                .into_iter()
                .filter(|k| config.offers(*k))
                .collect();
            // `a` and `m` count for the overlay they were pressed in only.
            let prefs = self.prefs.get().fresh(config.video.audio, config.video.mic);
            (
                prefs,
                config.delay.choices.clone(),
                config.ocr.enable,
                kinds,
            )
        };
        let kind = self.pending_kind.get();
        let weak: Weak<Daemon> = Rc::downgrade(self);
        let on_done: overlay::OnDone = Rc::new(move |done, cx| {
            if let Some(this) = weak.upgrade() {
                cx.defer(move |cx| this.finish(done, cx));
            }
        });
        let t = self.t;
        let shared = cx.update(|cx| {
            let theme = self.refresh_theme(cx);
            let setup = Setup {
                kind,
                kinds,
                delays,
                delay: prefs.delay,
                audio: prefs.audio,
                mic: prefs.mic,
                has_windows: true,
                handle: theme.m.handle_size,
                home,
                editor: Some(EditorSetup {
                    inks: theme.inks.clone(),
                    strokes: theme.strokes.clone(),
                    bright: theme.c("bright"),
                    ocr,
                    sizes: self.sizes.get(),
                    fonts: crate::fonts::EDITOR,
                }),
            };
            let mut model = Model::new(outputs, windows, setup);
            if let Some(mode) = mode {
                model.set_mode(mode);
            }
            if let Some(p) = grabbed.pointer {
                model.enter(home);
                model.motion(Point::new(p.x - desktop.x, p.y - desktop.y));
            }
            let pointer = grabbed.pointer.map(|p| {
                let surface = model.surface_rect(home);
                Pointer {
                    surface: home,
                    x: p.x - desktop.x - surface.x,
                    y: p.y - desktop.y - surface.y,
                    over: true,
                }
            });
            cx.new(|_| {
                let mut shared = Shared::new(model, shots, theme, t, on_done);
                shared.pointer = pointer;
                shared
            })
        });
        let mut opened = Vec::new();
        let mut numbers = Vec::new();
        let mut failure = None;
        for (index, (display, bounds)) in targets.into_iter().enumerate() {
            let number = Rc::new(Cell::new(None));
            let options = panel::overlay_options(display, bounds, index == home);
            let build = {
                let shared = shared.clone();
                let number = number.clone();
                move |window: &mut gpui::Window, cx: &mut App| {
                    let found = Sys::window_number(&*window);
                    if let Some(found) = found {
                        Sys::conceal(found);
                    }
                    number.set(found);
                    cx.new(|cx| SurfaceView::new(shared, index, window, cx))
                }
            };
            match cx.open_window(options, build).await {
                Ok(handle) => {
                    let handle: AnyWindowHandle = handle.into();
                    let found = number.get().or_else(|| {
                        cx.update(|cx| {
                            handle
                                .update(cx, |_, window, _| Sys::window_number(&*window))
                                .ok()
                                .flatten()
                        })
                    });
                    numbers.push(found);
                    opened.push(handle);
                }
                Err(e) => {
                    failure = Some(e);
                    break;
                }
            }
        }
        if let Some(e) = failure {
            cx.update(|cx| close(&opened, &[], cx));
            return Err(e.context("cannot open the overlay window"));
        }
        let mut fitted = 0;
        for number in numbers.iter().flatten() {
            if Sys::fit_overlay(*number) {
                fitted += 1;
            }
        }
        if fitted != opened.len() {
            screepy_core::log_warn!(
                "{fitted} of {} overlay windows could be fitted to their screen",
                opened.len()
            );
        }
        let previous = focus::previous(Sys::frontmost(), own_pid());
        self.session.replace(Some(Session {
            shared: shared.clone(),
            windows: opened,
            numbers: numbers.into_iter().flatten().collect(),
            previous,
            opened: Instant::now(),
            left_space: Cell::new(false),
        }));
        cx.update(|cx| cx.activate(true));
        self.check_focus(shared, cx);
        screepy_core::log_info!(
            "overlay: open after {} ms (capture {} ms, windows {} ms)",
            started.elapsed().as_millis(),
            captured.as_millis(),
            (started.elapsed() - captured).as_millis()
        );
        Ok(())
    }

    /// macOS applies an application's cursors only while it is active. If the activation
    /// did not take, hide the system cursor and draw one in the view instead.
    fn check_focus(self: &Rc<Self>, shared: Entity<Shared>, cx: &mut AsyncApp) {
        let this = self.clone();
        cx.spawn(async move |cx| {
            cx.background_executor().timer(FOCUS_CHECK).await;
            let numbers = this
                .session
                .borrow()
                .as_ref()
                .filter(|s| s.shared == shared)
                .map(|s| s.numbers.clone());
            let Some(numbers) = numbers else {
                return;
            };
            if Sys::active() {
                for number in numbers {
                    Sys::refresh_cursor(number);
                }
                return;
            }
            screepy_core::log_warn!(
                "overlay: Screepy did not become the active application, drawing the cursor"
            );
            Sys::hide_cursor();
            cx.update(|cx| {
                shared.update(cx, |s, cx| {
                    s.draw_cursor = true;
                    cx.notify();
                });
            });
        })
        .detach();
    }

    fn finish(self: &Rc<Self>, done: Done, cx: &mut App) {
        let Some(session) = self.session.take() else {
            return;
        };
        {
            let model = &session.shared.read(cx).model;
            self.prefs.set(model.prefs());
            if let Some(ed) = model.editor() {
                self.sizes.set(Some(ed.sizes()));
            }
        }
        match done {
            Done::Cancel => session.close(cx),
            Done::Record(req) => {
                session.close(cx);
                self.record(req, cx);
            }
            Done::Scroll(req) => {
                session.close(cx);
                self.scroll(req, cx);
            }
            Done::Ocr(plan) => {
                let image = session.shared.read(cx).crop(&plan);
                session.close(cx);
                match image {
                    Some(image) => {
                        let what = format!("{} · {}", self.t.kind(Kind::Text), files::clock());
                        self.read_text(image, what, plan.area, cx);
                    }
                    None => self.fail(
                        self.t.failed,
                        &anyhow!("the selection is outside the screen"),
                        cx,
                    ),
                }
            }
            Done::Pin(plan) => {
                let image = session.shared.read(cx).crop(&plan);
                session.close(cx);
                match image {
                    Some(image) => self.pin_edit(image, plan, cx),
                    None => self.fail(
                        self.t.failed,
                        &anyhow!("the selection is outside the screen"),
                        cx,
                    ),
                }
            }
            Done::Fire(plan) if plan.delay > 0 => {
                session.close(cx);
                self.delayed(plan, cx);
            }
            Done::Fire(plan) => {
                let image = session.shared.read(cx).crop(&plan);
                session.close(cx);
                match image {
                    Some(image) if plan.kind == Kind::Text => {
                        self.read_text(image, plan.what, plan.area, cx);
                    }
                    Some(image) if plan.kind == Kind::Qr => self.scan_qr(image, plan.area, cx),
                    Some(image) => self.deliver(image, Edit::of(plan), cx),
                    None => self.fail(
                        self.t.failed,
                        &anyhow!("the selection is outside the screen"),
                        cx,
                    ),
                }
            }
        }
    }

    fn with_overlay(&self, cx: &mut App, act: impl FnOnce(&mut Model, &Strings) -> Outcome) {
        let open = self.session.borrow().as_ref().map(|s| s.shared.clone());
        if let Some(shared) = open {
            overlay::apply(&shared, cx, act);
        }
    }

    // ---- delivery

    fn deliver(self: &Rc<Self>, image: RgbaImage, edit: Edit, cx: &mut App) {
        let config = self.config.borrow().clone();
        let t = self.t;
        let this = self.clone();
        let inks = self.theme.borrow().inks.clone();
        let (copy_only, what, area) = (edit.copy_only, edit.what.clone(), edit.area.clone());
        cx.spawn(async move |cx| {
            let stored = cx
                .background_executor()
                .spawn(async move {
                    let image = if edit.marks.is_empty() {
                        image
                    } else {
                        raster::flatten(
                            &image,
                            &edit.page,
                            &edit.marks,
                            &inks,
                            &crate::fonts::EDITOR,
                        )
                        .context(t.edit_failed)?
                    };
                    deliver::store_photo(&image, edit.copy_only, &config, t)
                })
                .await;
            cx.update(|cx| match stored {
                Ok(stored) => {
                    if let Err(e) = this.copy(&Clip::Png(stored.png), !copy_only) {
                        this.fail(t.failed, &e, cx);
                    }
                    screepy_core::log_info!("saved {}", stored.path.display());
                    let mut result = ShotResult::new(if copy_only {
                        ResultKind::Copy
                    } else {
                        ResultKind::Photo
                    });
                    result.image = Some(stored.path.clone());
                    result.file = Some(stored.path);
                    result.what = what;
                    result.dims = stored.dims;
                    result.area = area;
                    this.remember(&result, false, 0, cx);
                    this.show_card(result, cx);
                }
                Err(e) => this.fail(t.save_failed, &e, cx),
            });
        })
        .detach();
    }

    fn delayed(self: &Rc<Self>, plan: Plan, cx: &mut App) {
        let ticket = self.countdown.get() + 1;
        self.countdown.set(ticket);
        let this = self.clone();
        cx.spawn(async move |cx| {
            cx.background_executor()
                .timer(Duration::from_secs(u64::from(plan.delay)))
                .await;
            if this.countdown.get() != ticket {
                return;
            }
            let (scale, crop) = (plan.scale, plan.crop);
            let edit = Edit {
                what: plan.what,
                area: Some(plan.area),
                ..Edit::default()
            };
            this.settle(cx).await;
            let job = cx
                .background_executor()
                .spawn(async move { grab_crop(scale, crop) })
                .await;
            cx.update(|cx| this.reveal_pins(cx));
            cx.update(|cx| match job {
                Ok(image) => this.deliver(image, edit, cx),
                Err(e) => this.fail(this.t.failed, &e, cx),
            });
        })
        .detach();
    }

    fn screen(self: &Rc<Self>, all: bool, cx: &mut App) -> Reply {
        if self.session.borrow().is_some()
            || self.freezing.get()
            || self.recording()
            || self.scrolling()
        {
            return Reply::ok();
        }
        if !self.allowed(cx) {
            return Reply::err(NO_PERMISSION);
        }
        self.note_source();
        self.drop_history(cx);
        self.hide_card(cx);
        self.freezing.set(true);
        let this = self.clone();
        cx.spawn(async move |cx| {
            this.settle(cx).await;
            let job = cx
                .background_executor()
                .spawn(async move { grab_screen(all) })
                .await;
            cx.update(|cx| this.reveal_pins(cx));
            this.freezing.set(false);
            let edit = Edit {
                what: format!("{} · {}", this.t.modes[2], files::clock()),
                ..Edit::default()
            };
            cx.update(|cx| match job {
                Ok(image) => this.deliver(image, edit, cx),
                Err(e) => this.fail(this.t.failed, &e, cx),
            });
        })
        .detach();
        Reply::ok()
    }

    // ---- clipboard

    fn copy(&self, clip: &Clip, remember: bool) -> Result<()> {
        let was = Sys::clip_count();
        let before = remember.then(Sys::clip_read);
        let now = Sys::clip_write(clip)?;
        let mut ledger = self.clip.borrow_mut();
        if remember {
            ledger.note(before, now);
        } else {
            ledger.follow(was, now);
        }
        Ok(())
    }

    fn restore_clipboard(&self) {
        let restore = self.clip.borrow_mut().take(Sys::clip_count());
        let done = match restore {
            None => return,
            Some(Restore::Clear) => {
                Sys::clip_clear();
                Ok(clipboard::CLEARED)
            }
            Some(Restore::Put(snapshot)) => Sys::clip_put(&snapshot).map(|_| clipboard::RESTORED),
        };
        match done {
            Ok(what) => screepy_core::log_info!("clipboard: {what}"),
            Err(e) => screepy_core::log_error!("clipboard restore: {e:#}"),
        }
    }

    // ---- result card

    fn display_for(&self, area: Option<&Area>, cx: &App) -> Option<Spot> {
        let known = Sys::displays().unwrap_or_default();
        let outputs: Vec<OutputInfo> = known.iter().map(|d| d.output.clone()).collect();
        let named = area.and_then(|a| outputs.iter().position(|o| o.name == a.output));
        let index = named.unwrap_or_else(|| desk::focused(&outputs, Sys::pointer()));
        let wanted = known.get(index);
        let displays = cx.displays();
        let found = wanted
            .and_then(|w| {
                displays
                    .iter()
                    .find(|d| u64::from(d.id()) == u64::from(w.id))
            })
            .or_else(|| displays.first())?;
        let output = wanted.map(|w| w.output.clone());
        let screen = match &output {
            Some(o) => Rect::new(o.x, o.y, o.width, o.height),
            None => {
                let b = found.bounds();
                Rect::new(
                    0.0,
                    0.0,
                    f64::from(f32::from(b.size.width)),
                    f64::from(f32::from(b.size.height)),
                )
            }
        };
        Some(Spot {
            display: found.id(),
            visible: found.visible_bounds(),
            scale: wanted.map_or(2.0, |w| w.scale),
            name: output.map(|o| o.name).unwrap_or_default(),
            screen,
        })
    }

    fn show_card(self: &Rc<Self>, result: ShotResult, cx: &mut App) {
        self.hide_card(cx);
        let ticket = self.card_gen.get();
        let Some(spot) = self.display_for(result.area.as_ref(), cx) else {
            return;
        };
        let (display, area, scale) = (spot.display, spot.visible, spot.scale);
        let theme = self.refresh_theme(cx);
        let t = self.t;
        let this = self.clone();
        let source = result.image.clone();
        cx.spawn(async move |cx| {
            let thumb = match source {
                Some(path) => {
                    cx.background_executor()
                        .spawn(async move { thumb::make(&path, scale.max(1.0) * 2.0).ok() })
                        .await
                }
                None => None,
            };
            if this.card_gen.get() != ticket {
                return;
            }
            let thumb = thumb.map(|made| {
                let (sw, sh) = (f64::from(made.source.0), f64::from(made.source.1));
                card::Thumb {
                    size: thumb::frame_size(sw, sh, thumb::MAX_W, thumb::MAX_H),
                    image: card::render_image(made.image),
                }
            });
            let room = card::window_size(&result, thumb.as_ref(), &theme);
            let weak = Rc::downgrade(&this);
            let on_act: card::OnAct = Rc::new(move |act, cx| {
                if let Some(this) = weak.upgrade() {
                    this.card_act(act, cx);
                }
            });
            let kept = result.clone();
            let opened = cx
                .open_window(card::options(display, area, room), move |_, cx| {
                    cx.new(|cx| CardView::new(result, thumb, theme, t, on_act, cx))
                })
                .await;
            match opened {
                Ok(handle) => {
                    let number = cx.update(|cx| {
                        let number = handle
                            .update(cx, |_, window, _| Sys::window_number(&*window))
                            .ok()
                            .flatten();
                        let slot = CardSlot {
                            handle,
                            number,
                            result: kept,
                        };
                        if this.card_gen.get() == ticket {
                            this.card.replace(Some(slot));
                            number
                        } else {
                            slot.close(cx);
                            None
                        }
                    });
                    // Outside the App borrow: changing the style resizes the window.
                    if let Some(number) = number {
                        Sys::make_plain(number);
                        this.watch_card(ticket, number, cx).await;
                    }
                }
                Err(e) => screepy_core::log_error!("cannot open the result card: {e:#}"),
            }
        })
        .detach();
    }

    /// Ends the card's hover when the pointer is outside its window (see
    /// `CardView::pointer_left`), until the card closes.
    async fn watch_card(&self, ticket: u64, number: isize, cx: &mut AsyncApp) {
        loop {
            cx.background_executor().timer(CARD_WATCH).await;
            if self.card_gen.get() != ticket {
                return;
            }
            let outside = match (Sys::pointer(), Sys::frame(number)) {
                (Some(p), Some(f)) => !f.contains(p),
                _ => continue,
            };
            if !outside {
                continue;
            }
            let handle = self.card.borrow().as_ref().map(|slot| slot.handle);
            if let Some(handle) = handle {
                let _ = cx.update(|cx| handle.update(cx, |view, _, cx| view.pointer_left(cx)));
            }
        }
    }

    fn hide_card(&self, cx: &mut App) {
        self.card_gen.set(self.card_gen.get() + 1);
        if let Some(slot) = self.card.take() {
            slot.close(cx);
        }
    }

    fn card_act(self: &Rc<Self>, act: CardAct, cx: &mut App) {
        let Some((result, number)) = self
            .card
            .borrow()
            .as_ref()
            .map(|slot| (slot.result.clone(), slot.number))
        else {
            return;
        };
        let file = result.file.clone().or_else(|| result.image.clone());
        match act {
            CardAct::Dismiss => self.hide_card(cx),
            CardAct::Open => {
                self.hide_card(cx);
                if let Some(path) = file {
                    cx.open_with_system(&path);
                }
            }
            CardAct::Reveal => {
                self.hide_card(cx);
                if let Some(path) = file {
                    cx.reveal_path(&path);
                }
            }
            CardAct::Copy => {
                let copied = file
                    .context("nothing to copy")
                    .and_then(|path| Ok(clipboard::for_path(&path)?))
                    .and_then(|clip| self.copy(&clip, false));
                if let Err(e) = copied {
                    self.fail(self.t.failed, &e, cx);
                }
            }
            CardAct::Pin => {
                self.hide_card(cx);
                if let Some(path) = file {
                    let area = (result.kind == ResultKind::Photo)
                        .then_some(result.area)
                        .flatten();
                    let reply = self.pin_file(path, area, cx);
                    if !reply.ok {
                        self.notify(self.t.app, &reply.error, cx);
                    }
                }
            }
            CardAct::Trash => {
                self.hide_card(cx);
                if result_card::is_media(result.kind)
                    && let Some(file) = result.file.clone()
                {
                    self.restore_clipboard();
                    self.forget_file(&file, cx);
                    let mut doomed = vec![file];
                    doomed.extend(result.image.filter(|image| !doomed.contains(image)));
                    cx.background_executor()
                        .spawn(async move {
                            for path in doomed {
                                let _ = std::fs::remove_file(path);
                            }
                        })
                        .detach();
                }
            }
            CardAct::DragOut => {
                let started = match (number, file) {
                    (Some(number), Some(path)) => Sys::drag_file(number, &path, on_drag_end),
                    _ => Err(anyhow!("the card has no file to drag")),
                };
                if let Err(e) = started {
                    screepy_core::log_warn!("drag: {e:#}");
                    self.drag_ended(false, cx);
                }
            }
        }
    }

    fn drag_ended(&self, dropped: bool, cx: &mut App) {
        if dropped {
            self.hide_card(cx);
            return;
        }
        let open = self.card.borrow().as_ref().map(|slot| slot.handle);
        if let Some(handle) = open {
            let _ = handle.update(cx, |view, _, cx| view.drag_ended(cx));
        }
    }

    // ---- text and QR

    fn read_text(self: &Rc<Self>, image: RgbaImage, what: String, area: Area, cx: &mut App) {
        let t = self.t;
        let ocr = self.config.borrow().ocr.clone();
        if !ocr.engine.uses_vision() {
            screepy_core::log_warn!(
                "ocr.engine: only Vision reads text on macOS for now, using it"
            );
        }
        let this = self.clone();
        cx.spawn(async move |cx| {
            let job = cx
                .background_executor()
                .spawn(async move {
                    let path = deliver::scratch_image(
                        &image,
                        &files::runtime_dir(),
                        deliver::TEXT_PREFIX,
                    )?;
                    let (tags, missing) = vision::languages(&ocr.languages, &Sys::ocr_languages()?);
                    if !missing.is_empty() {
                        screepy_core::log_warn!(
                            "ocr: Vision has no model for {}",
                            missing.join(", ")
                        );
                    }
                    let seen = Sys::ocr(&path, &tags)?;
                    let (w, h) = (f64::from(image.width()), f64::from(image.height()));
                    let doc = vision::doc(&seen, w, h, vision::turkish(&tags));
                    anyhow::Ok((path, doc.all_text()))
                })
                .await;
            cx.update(|cx| match job {
                Ok((path, text)) => {
                    let mut result = ShotResult::new(ResultKind::Text);
                    result.empty = text.trim().is_empty();
                    if result.empty {
                        result.dims = t.no_text.to_owned();
                    } else {
                        if let Err(e) = this.copy(
                            &Clip::Text {
                                text: text.clone(),
                                secret: false,
                            },
                            false,
                        ) {
                            return this.fail(t.text_failed, &e, cx);
                        }
                        let (lines, chars) = model::stats(&text);
                        result.dims = (t.lines)(lines, chars);
                        result.body = text;
                    }
                    result.image = Some(path);
                    result.what = what;
                    result.area = Some(area);
                    this.show_card(result, cx);
                }
                Err(e) => {
                    screepy_core::log_error!("{e:#}");
                    this.fail(t.text_failed, &e, cx);
                }
            });
        })
        .detach();
    }

    fn scan_qr(self: &Rc<Self>, image: RgbaImage, area: Area, cx: &mut App) {
        let t = self.t;
        let this = self.clone();
        cx.spawn(async move |cx| {
            let job = cx
                .background_executor()
                .spawn(async move {
                    let path = deliver::scratch_image(
                        &image,
                        &files::runtime_dir(),
                        deliver::SCAN_PREFIX,
                    )?;
                    let codes = Sys::qr_codes(&path)?;
                    anyhow::Ok((path, codes.join("\n")))
                })
                .await;
            cx.update(|cx| match job {
                Ok((path, text)) => {
                    let mut result = ShotResult::new(ResultKind::Qr);
                    result.empty = text.is_empty();
                    if !result.empty
                        && let Err(e) = this.copy(
                            &Clip::Text {
                                text: text.clone(),
                                secret: true,
                            },
                            false,
                        )
                    {
                        return this.fail(t.qr_failed, &e, cx);
                    }
                    result.dims = (if result.empty { t.no_qr } else { t.qr_code }).to_owned();
                    result.image = Some(path);
                    result.body = text;
                    result.what = format!("{} · {}", t.kind(Kind::Qr), files::clock());
                    result.area = Some(area);
                    this.show_card(result, cx);
                }
                Err(e) => {
                    screepy_core::log_error!("{e:#}");
                    this.fail(t.qr_failed, &e, cx);
                }
            });
        })
        .detach();
    }

    // ---- window command

    fn window(self: &Rc<Self>, request: WindowRequest, reply: mpsc::Sender<Reply>, cx: &mut App) {
        if !self.allowed(cx) {
            let _ = reply.send(Reply::err(NO_PERMISSION));
            return;
        }
        let config = self.config.borrow().clone();
        let t = self.t;
        let this = self.clone();
        cx.spawn(async move |cx| {
            let job = cx
                .background_executor()
                .spawn(async move {
                    let list = Sys::toplevels()?;
                    let (query, output, copy) = match request {
                        WindowRequest::List => {
                            return Ok((Reply::text(window::listing(&list)), None, None));
                        }
                        WindowRequest::Capture {
                            query,
                            output,
                            copy,
                        } => (query, output, copy),
                    };
                    let target = window::select(&list, &query)?;
                    let image = Sys::capture_window(&target.id)?;
                    let rgb = files::opaque(&image);
                    let done = window::deliver(&rgb, &output, &config, t, &files::runtime_dir())?;
                    let png = if copy {
                        Some(files::encode(&rgb, screepy_core::config::Format::Png, 100)?)
                    } else {
                        None
                    };
                    let saved = match &done {
                        Delivered::Line(line) => {
                            let mut result = ShotResult::new(ResultKind::Photo);
                            result.image = Some(PathBuf::from(line));
                            result.file = Some(PathBuf::from(line));
                            result.what = format!("{} · {}", t.modes[1], files::clock());
                            result.dims = deliver::dims(rgb.width(), rgb.height());
                            Some((result, target.app_id.clone()))
                        }
                        Delivered::Nothing | Delivered::Data(_) => None,
                    };
                    let answer = match done {
                        Delivered::Nothing => Reply::ok(),
                        Delivered::Line(line) => Reply::text(line + "\n"),
                        Delivered::Data(path) => Reply::data(&path),
                    };
                    anyhow::Ok((answer, png, saved))
                })
                .await;
            let answer = match job {
                Ok((answer, png, saved)) => {
                    if let Some(png) = png
                        && let Err(e) = this.copy(&Clip::Png(png), false)
                    {
                        screepy_core::log_error!("window: {e:#}");
                    }
                    if let Some((result, bundle)) = saved {
                        cx.update(|cx| this.remember_from(&result, bundle, cx));
                    }
                    answer
                }
                Err(e) => {
                    let text = format!("{e:#}");
                    screepy_core::log_error!("window: {}", window::log_line(&text));
                    Reply::err(format!("{e:#}"))
                }
            };
            let _ = reply.send(answer);
        })
        .detach();
    }

    // ---- pins

    fn pin_file(self: &Rc<Self>, path: PathBuf, area: Option<Area>, cx: &mut App) -> Reply {
        let t = self.t;
        if !path.is_file() {
            return Reply::err(format!("{}: {}", t.pin_failed, path.display()));
        }
        let path = path.canonicalize().unwrap_or(path);
        let Some(spot) = self.display_for(area.as_ref(), cx) else {
            return Reply::err(t.pin_failed);
        };
        let area = area
            .filter(|a| a.output == spot.name && a.rect.usable())
            .map(|a| a.rect.translate(spot.screen.x, spot.screen.y));
        let theme = self.refresh_theme(cx);
        let this = self.clone();
        cx.spawn(async move |cx| {
            let source = path.clone();
            let decoded = cx
                .background_executor()
                .spawn(async move { load::decode_frames(&source) })
                .await;
            let frames = match decoded {
                Ok(frames) if !frames.is_empty() => frames,
                Ok(_) => return cx.update(|cx| this.notify(t.app, t.pin_failed, cx)),
                Err(e) => {
                    let body = format!("{}: {e}", t.pin_failed);
                    return cx.update(|cx| this.notify(t.app, &body, cx));
                }
            };
            let pixels = frames[0].0.dimensions();
            let model = Pin::new(pixels, spot.scale, spot.screen, area);
            let frames: Vec<_> = frames
                .into_iter()
                .map(|(image, delay)| (card::render_image(image), delay))
                .collect();
            let uid = this.pin_serial.get() + 1;
            this.pin_serial.set(uid);
            let weak = Rc::downgrade(&this);
            let on_event: pin::OnPin = Rc::new(move |uid, event, cx| {
                if let Some(this) = weak.upgrade() {
                    this.pin_event(uid, event, cx);
                }
            });
            let options = pin::options(spot.display, &spot.screen, &model.rect());
            let opened = cx
                .open_window(options, move |window, cx| {
                    cx.new(|cx| PinView::new(uid, model, frames, (theme, t), on_event, window, cx))
                })
                .await;
            match opened {
                Ok(handle) => cx.update(|cx| {
                    let number = handle
                        .update(cx, |_, window, _| Sys::window_number(&*window))
                        .ok()
                        .flatten();
                    if let Some(number) = number {
                        Sys::float(number);
                    }
                    this.pins.borrow_mut().push(PinSlot {
                        uid,
                        handle,
                        number,
                        path,
                    });
                    this.apply_pin(uid, cx);
                }),
                Err(e) => screepy_core::log_error!("cannot open the pin window: {e:#}"),
            }
        })
        .detach();
        Reply::ok()
    }

    fn pin_edit(self: &Rc<Self>, image: RgbaImage, plan: Plan, cx: &mut App) {
        let t = self.t;
        let inks = self.theme.borrow().inks.clone();
        let this = self.clone();
        let area = plan.area.clone();
        cx.spawn(async move |cx| {
            let stored = cx
                .background_executor()
                .spawn(async move {
                    let image = if plan.marks.is_empty() {
                        image
                    } else {
                        raster::flatten(
                            &image,
                            &plan.rect,
                            &plan.marks,
                            &inks,
                            &crate::fonts::EDITOR,
                        )
                        .context(t.edit_failed)?
                    };
                    deliver::store_pin(&image, &files::runtime_dir())
                })
                .await;
            cx.update(|cx| match stored {
                Ok(path) => {
                    let reply = this.pin_file(path, Some(area), cx);
                    if !reply.ok {
                        this.notify(t.app, &reply.error, cx);
                    }
                }
                Err(e) => this.fail(t.pin_failed, &e, cx),
            });
        })
        .detach();
    }

    fn pin_slot(&self, uid: u64) -> Option<(WindowHandle<PinView>, Option<isize>, PathBuf)> {
        let pins = self.pins.borrow();
        let slot = pins.iter().find(|slot| slot.uid == uid)?;
        Some((slot.handle, slot.number, slot.path.clone()))
    }

    fn apply_pin(self: &Rc<Self>, uid: u64, cx: &mut App) {
        let Some((handle, Some(number), _)) = self.pin_slot(uid) else {
            return;
        };
        let Ok(model) = handle.read_with(cx, |view, _| view.pin().clone()) else {
            return;
        };
        let (rect, alpha, through) = (
            model.rect(),
            model.shown_opacity(),
            !model.catches(Sys::pointer()),
        );
        // AppKit resizes the window synchronously and calls back into GPUI, which fails
        // while the App is borrowed; apply the frame from a task, outside the borrow.
        cx.spawn(async move |_| {
            Sys::set_frame(number, &rect);
            Sys::set_alpha(number, alpha);
            Sys::set_click_through(number, through);
        })
        .detach();
        if model.through() {
            self.watch_pins(cx);
        }
    }

    fn watch_pins(self: &Rc<Self>, cx: &mut App) {
        if self.watching.replace(true) {
            return;
        }
        let this = self.clone();
        cx.spawn(async move |cx| {
            loop {
                cx.background_executor().timer(PIN_WATCH).await;
                let any = cx.update(|cx| {
                    let pointer = Sys::pointer();
                    let mut any = false;
                    for slot in this.pins.borrow().iter() {
                        let Some(number) = slot.number else { continue };
                        let Ok(model) = slot.handle.read_with(cx, |view, _| view.pin().clone())
                        else {
                            continue;
                        };
                        if model.through() {
                            any = true;
                            Sys::set_click_through(number, !model.catches(pointer));
                        }
                    }
                    any
                });
                if !any {
                    this.watching.set(false);
                    return;
                }
            }
        })
        .detach();
    }

    fn pin_event(self: &Rc<Self>, uid: u64, event: PinEvent, cx: &mut App) {
        match event {
            PinEvent::Changed => self.apply_pin(uid, cx),
            PinEvent::Moved => {
                let Some((handle, Some(number), _)) = self.pin_slot(uid) else {
                    return;
                };
                if let Some(frame) = Sys::frame(number) {
                    let _ =
                        handle.update(cx, |view, _, _| view.pin_mut().moved_to(frame.x, frame.y));
                }
            }
            PinEvent::Run(cmd) => self.pin_cmd(uid, cmd, cx),
            PinEvent::Menu => {
                let Some((handle, _, _)) = self.pin_slot(uid) else {
                    return;
                };
                let others = self.pins.borrow().len() > 1;
                let Ok(items) =
                    handle.read_with(cx, |view, _| view.pin().menu(&self.t.menu, others))
                else {
                    return;
                };
                let entries: Vec<MenuEntry> = items
                    .into_iter()
                    .map(|item| match item.cmd {
                        Some(cmd) => {
                            MenuEntry::new(cmd.id(), item.title, None).checked(item.checked)
                        }
                        None => MenuEntry::separator(),
                    })
                    .collect();
                self.menu_pin.set(Some(uid));
                cx.spawn(async move |_| {
                    if let Err(e) = Sys::popup_menu(&entries) {
                        screepy_core::log_warn!("pin menu: {e:#}");
                    }
                })
                .detach();
            }
        }
    }

    fn pin_cmd(self: &Rc<Self>, uid: u64, cmd: PinCmd, cx: &mut App) {
        let Some((handle, _, path)) = self.pin_slot(uid) else {
            return;
        };
        match cmd {
            PinCmd::Copy => {
                let copied = clipboard::for_path(&path)
                    .map_err(anyhow::Error::from)
                    .and_then(|clip| self.copy(&clip, false));
                match copied {
                    Ok(()) => {
                        let _ = handle.update(cx, |view, _, cx| view.flash(cx));
                    }
                    Err(e) => self.fail(self.t.failed, &e, cx),
                }
            }
            PinCmd::SaveAs => self.save_pin_as(path, cx),
            PinCmd::Open => cx.open_with_system(&path),
            PinCmd::Reveal => cx.reveal_path(&path),
            PinCmd::Opacity(percent) => {
                let _ = handle.update(cx, |view, _, cx| {
                    view.pin_mut().set_opacity(percent);
                    cx.notify();
                });
                self.apply_pin(uid, cx);
            }
            PinCmd::Through => {
                let _ = handle.update(cx, |view, _, cx| {
                    let on = !view.pin().through();
                    view.pin_mut().set_through(on);
                    cx.notify();
                });
                self.apply_pin(uid, cx);
            }
            PinCmd::Close => self.close_pin(uid, cx),
            PinCmd::CloseAll => self.close_pins(cx),
        }
    }

    fn save_pin_as(self: &Rc<Self>, path: PathBuf, cx: &mut App) {
        let dir = files::pictures(&self.config.borrow(), self.t)
            .ok()
            .or_else(|| path.parent().map(PathBuf::from))
            .unwrap_or_default();
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
        let previous = focus::previous(Sys::frontmost(), own_pid());
        let floating: Vec<isize> = self.pins.borrow().iter().filter_map(|s| s.number).collect();
        cx.activate(true);
        let this = self.clone();
        cx.spawn(async move |cx| {
            // The save panel opens at the normal window level, below a floating pin. The
            // pins step down while it is open. Outside the App borrow, like every call
            // that changes a native window.
            for number in &floating {
                Sys::sink(*number);
            }
            let asked = cx.update(|cx| cx.prompt_for_new_path(&dir, name.as_deref()));
            let answer = asked.await;
            for number in this.pins.borrow().iter().filter_map(|s| s.number) {
                Sys::float(number);
            }
            if let focus::Move::Return(pid) =
                focus::after(previous, Sys::frontmost(), own_pid(), false)
            {
                Sys::hand_focus(pid);
            }
            let Ok(Ok(Some(target))) = answer else {
                return;
            };
            let saved = cx
                .background_executor()
                .spawn(async move {
                    std::fs::copy(&path, &target)
                        .with_context(|| format!("cannot write {}", target.display()))
                })
                .await;
            if let Err(e) = saved {
                cx.update(|cx| this.fail(this.t.save_failed, &e, cx));
            }
        })
        .detach();
    }

    fn close_pin(&self, uid: u64, cx: &mut App) {
        let mut pins = self.pins.borrow_mut();
        if let Some(at) = pins.iter().position(|slot| slot.uid == uid) {
            pins.remove(at).close(cx);
        }
    }

    fn close_pins(&self, cx: &mut App) {
        for slot in self.pins.take() {
            slot.close(cx);
        }
    }

    fn conceal_pins(&self) -> bool {
        let pins = self.pins.borrow();
        for number in pins.iter().filter_map(|slot| slot.number) {
            Sys::conceal(number);
        }
        !pins.is_empty()
    }

    fn reveal_pins(&self, cx: &App) {
        for slot in self.pins.borrow().iter() {
            if let (Some(number), Ok(alpha)) = (
                slot.number,
                slot.handle
                    .read_with(cx, |view, _| view.pin().shown_opacity()),
            ) {
                Sys::set_alpha(number, alpha);
            }
        }
    }

    async fn settle(&self, cx: &mut AsyncApp) {
        if self.conceal_pins() {
            cx.background_executor().timer(PIN_SETTLE).await;
        }
    }

    // ---- commands

    fn cancel(self: &Rc<Self>, cx: &mut App) {
        if self.freezing.get() {
            self.freeze_gen.set(self.freeze_gen.get() + 1);
        }
        self.countdown.set(self.countdown.get() + 1);
        self.cancel_countdown(cx);
        self.cancel_scroll(cx);
        if self.session.borrow().is_some() {
            self.finish(Done::Cancel, cx);
        }
    }

    fn edit_config(&self, cx: &App) {
        let path = Config::path();
        let opened = file::ensure(&path, self.t.pictures_dir, self.t.videos_dir)
            .and_then(|_| launch::open_text(&path));
        if let Err(e) = opened {
            self.fail(self.t.failed, &e, cx);
        }
    }

    fn open_log(&self, cx: &App) {
        let opened = screepy_core::log::path()
            .ok_or_else(|| anyhow!("cannot find the log directory"))
            .and_then(|path| launch::open_text(&path));
        if let Err(e) = opened {
            self.fail(self.t.failed, &e, cx);
        }
    }

    fn service(&self, step: Step) -> Reply {
        let done = match step {
            Step::Enable => Sys::set_login_item(true),
            Step::Disable => Sys::set_login_item(false),
            Step::Status => Ok(()),
        };
        if let Err(e) = done {
            return Reply::err(service::failure(step, &format!("{e:#}")));
        }
        self.refresh_menu();
        let state = Sys::login_item();
        Reply::text(match step {
            Step::Enable => service::enabled(state),
            Step::Disable => service::disabled(state),
            Step::Status => service::status(state),
        })
    }

    fn toggle_login(&self, cx: &App) {
        let on = !Sys::login_item().starts();
        if let Err(e) = Sys::set_login_item(on) {
            let step = if on { Step::Enable } else { Step::Disable };
            let text = service::failure(step, &format!("{e:#}"));
            screepy_core::log_error!("{text}");
            self.notify(self.t.app, &notify::detail(&text), cx);
        }
        self.refresh_menu();
    }

    fn facts(&self) -> Reply {
        let screen = if Sys::screen_access() {
            "granted"
        } else {
            "missing"
        };
        let mic = match Sys::mic_access() {
            MicAccess::Granted => "granted",
            MicAccess::Undecided => "not asked",
            MicAccess::Denied => "denied",
        };
        Reply::text(format!(
            "screen recording\t{screen}\nmicrophone\t{mic}\nnotifications\t{}\n{}\t{}\n",
            Sys::notification_state(),
            service::ROW,
            Sys::login_item().word()
        ))
    }

    fn quit(self: &Rc<Self>, cx: &mut App) {
        if let Some(session) = self.session.take() {
            session.close(cx);
        }
        self.shutdown_scroll(cx);
        let notified = self.shutdown_rec(cx);
        self.drop_history(cx);
        self.hide_card(cx);
        self.close_pins(cx);
        ipc::remove_socket();
        screepy_core::log::record(screepy_core::log::Level::Info, "daemon stopped");
        cx.spawn(async move |cx| {
            cx.background_executor()
                .timer(if notified {
                    QUIT_AFTER_NOTICE
                } else {
                    QUIT_DELAY
                })
                .await;
            cx.update(|cx| cx.quit());
        })
        .detach();
    }

    fn dispatch(self: &Rc<Self>, cmd: Command, cx: &mut App) -> Reply {
        match cmd {
            Command::Open { kind, mode } => return self.open(kind, mode, cx),
            Command::Screen => return self.screen(false, cx),
            Command::ScreenAll => return self.screen(true, cx),
            Command::Cancel => self.cancel(cx),
            Command::Capture => self.with_overlay(cx, |m, t| m.capture_now(t)),
            Command::Mode { mode } => {
                if self.session.borrow().is_some() {
                    self.with_overlay(cx, |m, _| {
                        m.set_mode(mode);
                        Outcome::Handled
                    });
                } else if self.freezing.get() {
                    self.pending_mode.set(Some(mode));
                }
            }
            Command::Reload => {
                if let Err(e) = self.reconfigure(cx) {
                    return Reply::err(format!("{e:#}"));
                }
            }
            Command::History => return self.toggle_history(cx),
            Command::Service { step } => return self.service(step),
            Command::Facts => return self.facts(),
            Command::Ping | Command::Window { .. } => {}
            Command::Quit => self.quit(cx),
            Command::RestoreClipboard => self.restore_clipboard(),
            Command::Pin { path } => return self.pin_file(path, None, cx),
            Command::UnpinAll => self.close_pins(cx),
            Command::Stop => {
                if self.scrolling() {
                    self.finish_scroll(cx);
                } else {
                    self.stop_rec(cx);
                }
            }
        }
        Reply::ok()
    }

    fn event(self: &Rc<Self>, event: Event, cx: &mut App) {
        match event {
            Event::Ipc(Command::Window { request }, reply) => self.window(request, reply, cx),
            Event::Ipc(cmd, reply) => {
                let _ = reply.send(self.dispatch(cmd, cx));
            }
            Event::HotKey(id) => match Slot::from_id(id) {
                Some(Slot::Open) => {
                    self.open(Kind::Photo, None, cx);
                }
                Some(Slot::Screen) => {
                    self.screen(false, cx);
                }
                Some(Slot::Record) => {
                    self.open(Kind::Video, None, cx);
                }
                Some(Slot::History) => {
                    self.toggle_history(cx);
                }
                None => {}
            },
            Event::Menu(id) => match MenuAction::from_id(id) {
                Some(
                    action @ (MenuAction::Open
                    | MenuAction::Scroll
                    | MenuAction::Record
                    | MenuAction::Gif
                    | MenuAction::Text
                    | MenuAction::Qr),
                ) => {
                    if let Some(kind) = action.kind() {
                        self.open(kind, None, cx);
                    }
                }
                Some(MenuAction::Log) => self.open_log(cx),
                Some(MenuAction::Login) => self.toggle_login(cx),
                Some(MenuAction::Version) => {}
                Some(MenuAction::Screen) => {
                    self.screen(false, cx);
                }
                Some(MenuAction::ScreenAll) => {
                    self.screen(true, cx);
                }
                Some(MenuAction::Config) => self.edit_config(cx),
                Some(MenuAction::Shortcuts) => self.show_shortcuts(cx),
                Some(MenuAction::History) => {
                    self.toggle_history(cx);
                }
                Some(MenuAction::Permissions) => {
                    if Sys::screen_access() {
                        cx.open_url(PRIVACY_URL);
                    } else {
                        self.ask_permission(cx);
                    }
                }
                Some(MenuAction::UnpinAll) => self.close_pins(cx),
                Some(MenuAction::Stop) => {
                    if self.scrolling() {
                        self.finish_scroll(cx);
                    } else {
                        self.stop_rec(cx);
                    }
                }
                Some(MenuAction::Quit) => self.quit(cx),
                None => {
                    if let Some(cmd) = HistoryCmd::from_id(id) {
                        self.history_menu(cmd, cx);
                    } else if let (Some(cmd), Some(uid)) =
                        (PinCmd::from_id(id), self.menu_pin.get())
                    {
                        self.pin_cmd(uid, cmd, cx);
                    }
                }
            },
            Event::ConfigChanged => {
                if let Err(e) = self.reconfigure(cx) {
                    screepy_core::log_error!("{e:#}");
                    self.notify(
                        self.t.config_invalid,
                        &notify::detail(&format!("{e:#}")),
                        cx,
                    );
                }
            }
            Event::SpaceChanged => {
                if self.history_open() {
                    self.close_history(true, cx);
                }
                let fresh = self.session.borrow().as_ref().map(|s| {
                    s.left_space.set(true);
                    s.opened.elapsed() < SPACE_GRACE
                });
                if fresh == Some(true) {
                    screepy_core::log_info!(
                        "the active Space changed while the overlay was opening, keeping it"
                    );
                    if let Some(s) = self.session.borrow().as_ref() {
                        s.left_space.set(false);
                    }
                } else if fresh.is_some() || self.freezing.get() {
                    screepy_core::log_info!("the active Space changed, closing the overlay");
                    self.cancel(cx);
                }
            }
            Event::DragEnded(dropped) => self.drag_ended(dropped, cx),
            Event::RecordEnded => self.stream_ended(cx),
            Event::Scroll(ticket, event) => self.scroll_event(ticket, event, cx),
            Event::Quit => self.quit(cx),
        }
    }
}

fn close(windows: &[AnyWindowHandle], numbers: &[isize], cx: &mut App) {
    Sys::show_cursor();
    for number in numbers {
        Sys::retire(*number);
    }
    for handle in windows {
        let _ = handle.update(cx, |_, window, _| window.remove_window());
    }
    windows::release_later(cx);
}

// ---- start

fn start(cx: &mut App, events: async_channel::Receiver<Event>) {
    cx.set_activation_policy(ActivationPolicy::Accessory);
    if let Err(e) = cx.text_system().add_fonts(crate::fonts::all()) {
        screepy_core::log_warn!("cannot load the embedded fonts, using the system ones: {e:#}");
    }
    let daemon = Daemon::new(cx);
    if let Err(e) = Sys::install_hotkeys(on_hot_key) {
        screepy_core::log_warn!("global shortcuts are off: {e:#}");
    }
    daemon.apply_keys(cx);
    daemon.start_history(cx);
    Sys::request_notifications();
    if let Err(e) = Sys::watch_spaces(on_space) {
        screepy_core::log_warn!("cannot watch for Space changes: {e:#}");
    }
    if let Err(e) = signals::watch(|| post(Event::Quit)) {
        screepy_core::log_warn!("cannot watch for signals: {e}");
    }
    if let Err(e) = file::watch(Config::path(), || post(Event::ConfigChanged)) {
        screepy_core::log_warn!("{e:#}");
    }
    if Sys::screen_access() {
        cx.background_executor()
            .spawn(async { Sys::prepare_capture() })
            .detach();
        daemon.offer_shortcuts(cx);
    } else {
        daemon.ask_permission(cx);
    }
    screepy_core::log::record(
        screepy_core::log::Level::Info,
        &format!("daemon {} started", ipc::VERSION),
    );
    cx.spawn(async move |cx| {
        while let Ok(event) = events.recv().await {
            cx.update(|cx| daemon.event(event, cx));
        }
    })
    .detach();
}

pub fn run() -> ExitCode {
    crate::logsink::install();
    let (tx, rx) = async_channel::unbounded();
    let _ = EVENTS.set(tx);
    if let Err(e) = ipc::listen(answer) {
        screepy_core::log_error!("{e:#}");
        return ExitCode::FAILURE;
    }
    ui::application()
        .with_assets(Assets)
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx| start(cx, rx));
    ipc::remove_socket();
    ExitCode::SUCCESS
}
