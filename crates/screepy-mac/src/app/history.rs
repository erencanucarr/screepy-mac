use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use anyhow::Context as _;
use gpui::{App, AppContext, AsyncApp, RenderImage};
use screepy_core::clipboard;
use screepy_core::geom::Rect;
use screepy_core::history::panel::{self, Act, FADE_STEP_MS, ICON_PIXELS, Item, MenuCmd, MenuItem};
use screepy_core::history::resize::{self, Size, Sizes};
use screepy_core::history::{self, App as Source, New, SWEEP_SECS, Store};
use screepy_core::ipc::Reply;
use screepy_core::pins::load;
use screepy_core::shot::{ResultKind, ShotResult};

use super::windows::Slot;
use super::{Daemon, own_pid};
use crate::focus;
use crate::platform::host::{Host, MenuEntry, Sys};
use crate::ui::card::render_image;
use crate::ui::history::{self as view, HistoryView, Icons, Picture, Pictures, Sharp, Signal};

const FADE_OUT_MS: u32 = 110;
const LEFT_CHECK: Duration = Duration::from_millis(180);

type Shelf = Arc<Mutex<Store>>;

struct Open {
    slot: Slot<HistoryView>,
    previous: Option<i32>,
    upright: bool,
    shift: (f64, f64),
}

pub(super) struct History {
    store: Option<Shelf>,
    panel: RefCell<Option<Open>>,
    ticket: Cell<u64>,
    opening: Cell<bool>,
    source: RefCell<Option<Source>>,
    icons: RefCell<HashMap<String, Option<Arc<RenderImage>>>>,
    sizes: RefCell<Sizes>,
    sizes_at: Option<PathBuf>,
}

struct Loaded {
    items: Vec<Item>,
    pictures: Pictures,
}

fn lock(store: &Mutex<Store>) -> MutexGuard<'_, Store> {
    store.lock().unwrap_or_else(PoisonError::into_inner)
}

fn load(store: &Mutex<Store>, hours: u32, known: &HashSet<String>) -> Loaded {
    let (items, thumbs) = {
        let mut store = lock(store);
        store.prune(history::now_ms().div_euclid(1000), hours);
        let items: Vec<Item> = store
            .entries()
            .iter()
            .map(|entry| Item {
                entry: entry.clone(),
                present: store.present(entry),
            })
            .collect();
        let thumbs: Vec<(String, PathBuf)> = store
            .entries()
            .iter()
            .filter(|entry| !known.contains(&entry.id))
            .filter_map(|entry| Some((entry.id.clone(), store.thumb(entry)?)))
            .collect();
        (items, thumbs)
    };
    let pictures = thumbs
        .into_iter()
        .filter_map(|(id, path)| {
            let image = load::first_frame(&path).ok()?;
            let pixels = image.dimensions();
            let picture = Picture {
                image: render_image(image),
                pixels,
            };
            Some((id, picture))
        })
        .collect();
    Loaded { items, pictures }
}

fn sharpened(store: &Mutex<Store>, id: &str, density: f64, have: u32) -> Sharp {
    let path = {
        let store = lock(store);
        store.find(id).and_then(|entry| store.picture(entry))
    };
    let image = path
        .and_then(|path| load::first_frame(&path).ok())
        .and_then(|image| history::sharper(&image, density, have));
    Sharp {
        wide: image.as_ref().map_or(0, image::RgbaImage::width),
        image: image.map(render_image),
        density,
    }
}

fn menu_entries(items: &[MenuItem]) -> Vec<MenuEntry> {
    items
        .iter()
        .map(|item| match item.cmd {
            Some(cmd) => {
                let entry = MenuEntry::new(cmd.id(), item.title, None);
                if item.enabled {
                    entry
                } else {
                    entry.disabled()
                }
            }
            None => MenuEntry::separator(),
        })
        .collect()
}

impl History {
    pub(super) fn new() -> History {
        let sizes_at = history::dir().map(|dir| dir.join(resize::FILE));
        let sizes = sizes_at.as_deref().map(Sizes::load).unwrap_or_default();
        let store = history::dir().map(|dir| Arc::new(Mutex::new(Store::open(dir))));
        if store.is_none() {
            screepy_core::log_warn!("no folder for the capture history, so it stays off");
        }
        History {
            store,
            panel: RefCell::new(None),
            ticket: Cell::new(0),
            opening: Cell::new(false),
            source: RefCell::new(None),
            icons: RefCell::new(HashMap::new()),
            sizes: RefCell::new(sizes),
            sizes_at,
        }
    }

    fn bump(&self) -> u64 {
        let ticket = self.ticket.get() + 1;
        self.ticket.set(ticket);
        ticket
    }
}

impl Daemon {
    fn history_hours(&self) -> u32 {
        self.config.borrow().history.hours
    }

    pub(super) fn history_on(&self) -> bool {
        self.history.store.is_some() && self.config.borrow().history.enabled()
    }

    pub(super) fn history_open(&self) -> bool {
        self.history.panel.borrow().is_some() || self.history.opening.get()
    }

    pub(super) fn start_history(self: &Rc<Self>, cx: &mut App) {
        let Some(store) = self.history.store.clone() else {
            return;
        };
        let this = self.clone();
        cx.spawn(async move |cx| {
            loop {
                let hours = this.history_hours();
                let shelf = store.clone();
                let removed =
                    cx.background_executor()
                        .spawn(async move {
                            lock(&shelf).prune(history::now_ms().div_euclid(1000), hours)
                        })
                        .await;
                if removed > 0 {
                    screepy_core::log_info!("history: dropped {removed} old captures");
                    cx.update(|cx| this.reload_history(cx));
                }
                cx.background_executor()
                    .timer(Duration::from_secs(SWEEP_SECS))
                    .await;
            }
        })
        .detach();
    }

    pub(super) fn history_reconfigured(self: &Rc<Self>, cx: &mut App) {
        let Some(store) = self.history.store.clone() else {
            return;
        };
        let hours = self.history_hours();
        if hours == 0 {
            self.drop_history(cx);
        }
        let this = self.clone();
        cx.spawn(async move |cx| {
            let removed = cx
                .background_executor()
                .spawn(async move { lock(&store).prune(history::now_ms().div_euclid(1000), hours) })
                .await;
            if removed > 0 {
                cx.update(|cx| this.reload_history(cx));
            }
        })
        .detach();
    }

    pub(super) fn note_source(&self) {
        let behind = || {
            let open = self.history.panel.borrow();
            open.as_ref().and_then(|open| open.previous)
        };
        let Some(pid) = focus::previous(Sys::frontmost(), own_pid()).or_else(behind) else {
            return;
        };
        let found = Sys::app_of(pid).map(|(bundle, name)| Source { bundle, name });
        self.history.source.replace(found);
    }

    pub(super) fn remember(
        self: &Rc<Self>,
        result: &ShotResult,
        scroll: bool,
        millis: u64,
        cx: &mut App,
    ) {
        if !self.history_on() {
            return;
        }
        let Some(store) = self.history.store.clone() else {
            return;
        };
        let Some(mut new) = New::of(result, scroll) else {
            return;
        };
        new.millis = millis;
        new.app = self.history.source.borrow().clone();
        self.keep(store, new, cx);
    }

    pub(super) fn remember_from(
        self: &Rc<Self>,
        result: &ShotResult,
        bundle: String,
        cx: &mut App,
    ) {
        if !self.history_on() {
            return;
        }
        let (Some(store), Some(mut new)) = (self.history.store.clone(), New::of(result, false))
        else {
            return;
        };
        let name = Sys::app_name(&bundle).unwrap_or_default();
        new.app = Some(Source { bundle, name }).filter(|app| !app.bundle.is_empty());
        self.keep(store, new, cx);
    }

    fn keep(self: &Rc<Self>, store: Shelf, new: New, cx: &mut App) {
        let this = self.clone();
        cx.spawn(async move |cx| {
            let added = cx
                .background_executor()
                .spawn(async move { lock(&store).add(new, history::now_ms()) })
                .await;
            match added {
                Ok(entry) => {
                    screepy_core::log_info!("history: kept {} as {}", entry.what, entry.id);
                    cx.update(|cx| this.reload_history(cx));
                }
                Err(e) => screepy_core::log_warn!("history: {e:#}"),
            }
        })
        .detach();
    }

    pub(super) fn remember_now(&self, result: &ShotResult, millis: u64) {
        if !self.history_on() {
            return;
        }
        let (Some(store), Some(mut new)) = (&self.history.store, New::of(result, false)) else {
            return;
        };
        new.millis = millis;
        new.app = self.history.source.borrow().clone();
        if let Err(e) = lock(store).add(new, history::now_ms()) {
            screepy_core::log_warn!("history: {e:#}");
        }
    }

    pub(super) fn forget_file(self: &Rc<Self>, path: &Path, cx: &mut App) {
        let Some(store) = self.history.store.clone() else {
            return;
        };
        let path = path.to_owned();
        let this = self.clone();
        cx.spawn(async move |cx| {
            let removed = cx
                .background_executor()
                .spawn(async move { lock(&store).forget_file(&path) })
                .await;
            if removed > 0 {
                cx.update(|cx| this.reload_history(cx));
            }
        })
        .detach();
    }

    fn icons_for(&self, items: &[Item]) -> Icons {
        let mut cache = self.history.icons.borrow_mut();
        let mut icons = Icons::new();
        for bundle in items
            .iter()
            .filter_map(|item| item.entry.app.as_ref())
            .map(|app| app.bundle.as_str())
        {
            if icons.contains_key(bundle) {
                continue;
            }
            let icon = cache
                .entry(bundle.to_owned())
                .or_insert_with(|| Sys::app_icon(bundle, ICON_PIXELS).map(render_image));
            if let Some(icon) = icon {
                icons.insert(bundle.to_owned(), icon.clone());
            }
        }
        icons
    }

    fn history_view(&self) -> Option<(gpui::WindowHandle<HistoryView>, Option<isize>)> {
        self.history
            .panel
            .borrow()
            .as_ref()
            .map(|open| (open.slot.handle, open.slot.number))
    }

    fn reload_history(self: &Rc<Self>, cx: &mut App) {
        let (Some(store), Some((handle, _))) = (self.history.store.clone(), self.history_view())
        else {
            return;
        };
        let known: HashSet<String> = handle
            .update(cx, |view, _, _| view.pictured())
            .unwrap_or_default();
        let hours = self.history_hours();
        let ticket = self.history.ticket.get();
        let this = self.clone();
        cx.spawn(async move |cx| {
            let loaded = cx
                .background_executor()
                .spawn(async move { load(&store, hours, &known) })
                .await;
            if this.history.ticket.get() != ticket {
                return;
            }
            cx.update(|cx| {
                let icons = this.icons_for(&loaded.items);
                let now = history::now_ms().div_euclid(1000);
                let _ = handle.update(cx, |view, _, cx| {
                    view.refresh(loaded.items, loaded.pictures, icons, now, cx);
                });
            });
        })
        .detach();
    }

    pub(super) fn toggle_history(self: &Rc<Self>, cx: &mut App) -> Reply {
        if !self.history_on() {
            return Reply::err(self.t.mac.hist_off);
        }
        if self.history_open() {
            self.close_history(false, cx);
        } else if self.session.borrow().is_none() && !self.freezing.get() {
            self.open_history(cx);
        }
        Reply::ok()
    }

    fn open_history(self: &Rc<Self>, cx: &mut App) {
        let Some(store) = self.history.store.clone() else {
            return;
        };
        let Some(spot) = self.display_for(None, cx) else {
            return;
        };
        let side = |v: gpui::Pixels| f64::from(f32::from(v));
        let visible = Rect::new(
            side(spot.visible.origin.x),
            side(spot.visible.origin.y),
            side(spot.visible.size.width),
            side(spot.visible.size.height),
        );
        let position = self.config.borrow().history.position;
        let saved = self.history.sizes.borrow().get(position.upright());
        let frame = resize::frame(&visible, position, saved);
        let display = spot.display;
        let theme = self.refresh_theme(cx);
        let hours = self.history_hours();
        let t = self.t;
        let ticket = self.history.bump();
        self.history.opening.set(true);
        let previous = focus::previous(Sys::frontmost(), own_pid());
        let this = self.clone();
        cx.spawn(async move |cx| {
            let loaded = cx
                .background_executor()
                .spawn(async move { load(&store, hours, &HashSet::new()) })
                .await;
            if this.history.ticket.get() != ticket {
                return;
            }
            let weak = Rc::downgrade(&this);
            let on: view::OnSignal = Rc::new(move |signal, cx| {
                if let Some(this) = weak.upgrade() {
                    this.history_signal(signal, cx);
                }
            });
            let run = theme.m.anim;
            let setup = view::Setup {
                icons: cx.update(|_| this.icons_for(&loaded.items)),
                items: loaded.items,
                pictures: loaded.pictures,
                hours,
                position,
                visible,
                frame,
                pointer: Rc::new(Sys::pointer),
                now: history::now_ms().div_euclid(1000),
                theme,
                t,
                on,
            };
            cx.update(|cx| cx.activate(true));
            let opened = cx
                .open_window(view::options(display, &frame), move |window, cx| {
                    if let Some(number) = Sys::window_number(&*window) {
                        Sys::conceal(number);
                    }
                    cx.new(|cx| HistoryView::new(setup, window, cx))
                })
                .await;
            let handle = match opened {
                Ok(handle) => handle,
                Err(e) => {
                    screepy_core::log_error!("cannot open the capture history: {e:#}");
                    if this.history.ticket.get() == ticket {
                        this.history.opening.set(false);
                    }
                    return;
                }
            };
            let number = cx.update(|cx| {
                handle
                    .update(cx, |_, window, _| Sys::window_number(&*window))
                    .ok()
                    .flatten()
            });
            let slot = Slot { handle, number };
            if this.history.ticket.get() != ticket {
                cx.update(|cx| slot.close(cx));
                return;
            }
            this.history.opening.set(false);
            this.history.panel.replace(Some(Open {
                slot,
                previous,
                upright: position.upright(),
                shift: (0.0, 0.0),
            }));
            cx.update(|cx| {
                let _ = handle.update(cx, |view, _, cx| view.listen(cx));
            });
            let Some(number) = number else {
                return;
            };
            let frosted = Sys::frost(number, panel::RADIUS);
            Sys::claim_clicks(number);
            if let (Some(real), Some(open)) =
                (Sys::frame(number), this.history.panel.borrow_mut().as_mut())
            {
                open.shift = (real.x - frame.x, real.y - frame.y);
            }
            cx.update(|cx| {
                let _ = handle.update(cx, |view, _, cx| view.set_frosted(frosted, cx));
            });
            for alpha in panel::fade(0.0, 1.0, run) {
                if this.history.ticket.get() != ticket {
                    return;
                }
                Sys::set_alpha(number, alpha);
                cx.background_executor()
                    .timer(Duration::from_millis(FADE_STEP_MS))
                    .await;
            }
        })
        .detach();
    }

    pub(super) fn drop_history(&self, cx: &mut App) {
        self.history.bump();
        self.history.opening.set(false);
        if let Some(open) = self.history.panel.take() {
            open.slot.close(cx);
        }
    }

    pub(super) fn close_history(&self, left_space: bool, cx: &mut App) {
        self.history.bump();
        self.history.opening.set(false);
        let Some(open) = self.history.panel.take() else {
            return;
        };
        cx.spawn(async move |cx| {
            match focus::after(open.previous, Sys::frontmost(), own_pid(), left_space) {
                focus::Move::Keep => {}
                focus::Move::Release => Sys::resign_focus(),
                focus::Move::Return(pid) => {
                    if !Sys::hand_focus(pid) {
                        Sys::resign_focus();
                    }
                }
            }
            if let Some(number) = open.slot.number {
                for alpha in panel::fade(1.0, 0.0, FADE_OUT_MS) {
                    Sys::set_alpha(number, alpha);
                    cx.background_executor()
                        .timer(Duration::from_millis(FADE_STEP_MS))
                        .await;
                }
            }
            cx.update(|cx| open.slot.close(cx));
        })
        .detach();
    }

    fn history_left(self: &Rc<Self>, cx: &mut App) {
        let ticket = self.history.ticket.get();
        let this = self.clone();
        cx.spawn(async move |cx: &mut AsyncApp| {
            cx.background_executor().timer(LEFT_CHECK).await;
            if this.history.ticket.get() == ticket && !Sys::active() {
                cx.update(|cx| this.close_history(false, cx));
            }
        })
        .detach();
    }

    fn history_signal(self: &Rc<Self>, signal: Signal, cx: &mut App) {
        match signal {
            Signal::Close => self.close_history(false, cx),
            Signal::Left => self.history_left(cx),
            Signal::Restyle => {
                let theme = self.refresh_theme(cx);
                if let Some((handle, _)) = self.history_view() {
                    let _ = handle.update(cx, |view, _, cx| view.set_theme(theme, cx));
                }
            }
            Signal::Frame(frame) => self.history_frame(frame, cx),
            Signal::Sized(size) => self.history_sized(size, cx),
            Signal::Sharpen { wants, density } => self.history_sharpen(wants, density, cx),
            Signal::Menu(items) => {
                let entries = menu_entries(&items);
                cx.spawn(async move |_| {
                    if let Err(e) = Sys::popup_menu(&entries) {
                        screepy_core::log_warn!("history menu: {e:#}");
                    }
                })
                .detach();
            }
            Signal::Act(act) => self.history_act(act, cx),
        }
    }

    fn history_frame(&self, frame: Rect, cx: &mut App) {
        let open = self.history.panel.borrow();
        let Some((number, (dx, dy))) = open
            .as_ref()
            .and_then(|open| Some((open.slot.number?, open.shift)))
        else {
            return;
        };
        let frame = resize::whole(&Rect::new(frame.x + dx, frame.y + dy, frame.w, frame.h));
        cx.spawn(async move |_| Sys::set_frame(number, &frame))
            .detach();
    }

    fn history_sized(&self, size: Option<Size>, cx: &mut App) {
        let (upright, number) = match self.history.panel.borrow().as_ref() {
            Some(open) => (open.upright, open.slot.number),
            None => return,
        };
        let sizes = {
            let mut sizes = self.history.sizes.borrow_mut();
            sizes.set(upright, size);
            *sizes
        };
        if let Some(number) = number {
            cx.spawn(async move |_| {
                Sys::frost(number, panel::RADIUS);
            })
            .detach();
        }
        let Some(path) = self.history.sizes_at.clone() else {
            return;
        };
        cx.background_executor()
            .spawn(async move {
                if let Err(e) = sizes.save(&path) {
                    screepy_core::log_warn!("history: the panel size was not saved: {e:#}");
                }
            })
            .detach();
    }

    fn history_sharpen(self: &Rc<Self>, wants: Vec<(String, u32)>, density: f64, cx: &mut App) {
        let (Some(store), Some((handle, _))) = (self.history.store.clone(), self.history_view())
        else {
            return;
        };
        let ticket = self.history.ticket.get();
        let this = self.clone();
        cx.spawn(async move |cx| {
            for (id, have) in wants {
                let due = cx.update(|cx| {
                    handle
                        .update(cx, |view, _, _| view.awaits(&id))
                        .unwrap_or(false)
                });
                if this.history.ticket.get() != ticket {
                    return;
                }
                if !due {
                    continue;
                }
                let shelf = store.clone();
                let key = id.clone();
                let sharp = cx
                    .background_executor()
                    .spawn(async move { sharpened(&shelf, &key, density, have) })
                    .await;
                if this.history.ticket.get() != ticket {
                    return;
                }
                cx.update(|cx| {
                    let _ = handle.update(cx, |view, window, cx| {
                        view.add_sharp(id, sharp, window, cx);
                    });
                });
            }
        })
        .detach();
    }

    pub(super) fn history_menu(&self, cmd: MenuCmd, cx: &mut App) {
        if let Some((handle, _)) = self.history_view() {
            let _ = handle.update(cx, |view, _, cx| view.command(cmd, cx));
        }
    }

    fn history_target(&self, id: &str) -> Option<PathBuf> {
        let store = self.history.store.as_ref()?;
        let store = lock(store);
        store.find(id).and_then(|entry| store.target(entry))
    }

    fn history_edit(&self, cx: &mut App, edit: impl FnOnce(&mut Store) + Send + 'static) {
        let Some(store) = self.history.store.clone() else {
            return;
        };
        cx.background_executor()
            .spawn(async move { edit(&mut lock(&store)) })
            .detach();
    }

    fn history_act(self: &Rc<Self>, act: Act, cx: &mut App) {
        match act {
            Act::Restore(id) => {
                let result = self.history.store.as_ref().and_then(|store| {
                    let store = lock(store);
                    store
                        .find(&id)
                        .and_then(|entry| store.result(entry, self.t))
                });
                match result {
                    Some(mut result) => {
                        if result.kind == ResultKind::Copy {
                            result.kind = ResultKind::Photo;
                        }
                        self.close_history(false, cx);
                        self.show_card(result, cx);
                    }
                    None => self.notify(self.t.app, self.t.mac.hist_failed, cx),
                }
            }
            Act::Copy(id) => {
                let copied = self
                    .history_target(&id)
                    .context("the capture's file is gone")
                    .and_then(|path| Ok(clipboard::for_path(&path)?))
                    .and_then(|clip| self.copy(&clip, false));
                if let Err(e) = copied {
                    self.fail(self.t.failed, &e, cx);
                }
            }
            Act::Open(id) => {
                if let Some(path) = self.history_target(&id) {
                    self.close_history(false, cx);
                    cx.open_with_system(&path);
                }
            }
            Act::Reveal(id) => {
                if let Some(path) = self.history_target(&id) {
                    self.close_history(false, cx);
                    cx.reveal_path(&path);
                }
            }
            Act::Remove(id) => self.history_edit(cx, move |store| {
                store.remove(&id);
            }),
            Act::Clear => self.history_edit(cx, |store| {
                let removed = store.clear();
                screepy_core::log_info!("history: cleared {removed} captures");
            }),
        }
    }
}
