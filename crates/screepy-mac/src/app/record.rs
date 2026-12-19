use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use anyhow::{Result, anyhow};
use gpui::{App, AppContext, AsyncApp};
use screepy_core::config::Config;
use screepy_core::i18n::Strings;
use screepy_core::record::{self, Audio, Lost, Phase, RecordRequest, Session, Shape, Stop, Tick};
use screepy_core::result_card::thumb;
use screepy_core::shot::{Area, Kind, ResultKind, ShotResult};
use screepy_core::{files, notify};

use super::windows::{self, Slot, Stage};
use super::{Daemon, Event, post};
use crate::platform::host::{Host, MicAccess, RecordSpec, Recorded, Sys, Target};
use crate::ui::record::{self as view, Act, Face, IndicatorView, Look, SpotView};

const START_DELAY: Duration = Duration::from_millis(250);
const SECOND: Duration = Duration::from_secs(1);
const THUMB_PREFIX: &str = "screepy-rec-thumb-";
const NO_MIC_ACCESS: &str = "the Microphone permission is missing; allow Screepy in System \
Settings > Privacy & Security > Microphone";

pub(super) struct Rec {
    ticket: u64,
    session: Session,
    indicator: Option<Slot<IndicatorView>>,
    spot: Option<Slot<SpotView>>,
    file: Option<PathBuf>,
    thumb: Option<PathBuf>,
}

impl Rec {
    fn close(&self, cx: &mut App) {
        if let Some(slot) = &self.indicator {
            slot.close(cx);
        }
        if let Some(slot) = &self.spot {
            slot.close(cx);
        }
    }

    fn numbers(&self) -> Vec<isize> {
        let indicator = self.indicator.as_ref().and_then(|s| s.number);
        let spot = self.spot.as_ref().and_then(|s| s.number);
        indicator.into_iter().chain(spot).collect()
    }
}

/// What the start had to give up.
enum Loss {
    Mic(String),
    Sound(String),
}

struct Launched {
    losses: Vec<Loss>,
    thumb: Option<PathBuf>,
}

fn on_stream_end() {
    post(Event::RecordEnded);
}

fn clear_thumbs() {
    let Ok(dir) = std::fs::read_dir(files::runtime_dir()) else {
        return;
    };
    for entry in dir.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with(THUMB_PREFIX) && name.ends_with(".png") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// A still of the recorded area for the result card, no larger than the card can show.
fn still(spec: &RecordSpec, crop: (u32, u32)) -> Result<PathBuf> {
    let size = thumb::still_size(crop.0, crop.1, thumb::STILL_DENSITY);
    Sys::region_open(spec.display, &spec.source, size, &spec.hide)?;
    let image = Sys::region_grab();
    Sys::region_close();
    clear_thumbs();
    let path = files::runtime_dir().join(format!("{THUMB_PREFIX}{}.png", files::stamp()));
    image?.save(&path)?;
    Ok(path)
}

/// Starts the stream, giving up the microphone first and all sound second when the
/// system refuses them.
fn launch(mut spec: RecordSpec, crop: (u32, u32)) -> Result<Launched> {
    let mut losses = Vec::new();
    let mut audio = Audio {
        system: spec.system,
        mic: spec.mic,
    };
    if audio.mic {
        let allowed = match Sys::mic_access() {
            MicAccess::Granted => true,
            MicAccess::Undecided => Sys::request_mic_access(),
            MicAccess::Denied => false,
        };
        if !allowed {
            screepy_core::log_warn!("{NO_MIC_ACCESS}");
            audio.mic = false;
            losses.push(Loss::Mic(NO_MIC_ACCESS.to_owned()));
        }
    }
    loop {
        (spec.system, spec.mic) = (audio.system, audio.mic);
        let error = match Sys::record_start(&spec, on_stream_end) {
            Ok(()) => break,
            Err(e) => e,
        };
        let _ = std::fs::remove_file(&spec.path);
        let why = notify::detail(&format!("{error:#}"));
        match audio.degrade() {
            Some(Lost::Mic) => {
                screepy_core::log_warn!("recording without the microphone: {error:#}");
                losses.push(Loss::Mic(why));
            }
            Some(Lost::All) => {
                screepy_core::log_warn!("recording without sound: {error:#}");
                losses.push(Loss::Sound(why));
            }
            None => return Err(error),
        }
    }
    let thumb = match still(&spec, crop) {
        Ok(path) => Some(path),
        Err(e) => {
            screepy_core::log_warn!("no thumbnail for the recording: {e:#}");
            None
        }
    };
    Ok(Launched { losses, thumb })
}

fn target_of(req: &RecordRequest, config: &Config, t: &Strings) -> Result<PathBuf> {
    let dir = files::videos(config, t)?;
    let name = files::name(config, req.kind);
    let ext = if req.kind == Kind::Gif { "gif" } else { "mp4" };
    Ok(files::unique(&dir, &name, ext))
}

fn spec_of(
    req: &RecordRequest,
    shape: &Shape,
    path: PathBuf,
    hide: Vec<isize>,
) -> Result<RecordSpec> {
    let display = req
        .output
        .name
        .parse()
        .map_err(|_| anyhow!("display {} has no number", req.output.name))?;
    let audio = Audio::of(req);
    Ok(RecordSpec {
        display,
        source: shape.source,
        size: shape.size,
        fps: shape.fps,
        system: audio.system,
        mic: audio.mic,
        target: if req.kind == Kind::Gif {
            Target::Gif
        } else {
            Target::Mp4 {
                bit_rate: shape.bit_rate,
            }
        },
        path,
        hide,
    })
}

impl Daemon {
    pub(super) fn recording(&self) -> bool {
        self.rec.borrow().is_some()
    }

    fn rec_ticket(&self) -> Option<u64> {
        self.rec.borrow().as_ref().map(|r| r.ticket)
    }

    fn with_rec<R>(&self, ticket: u64, act: impl FnOnce(&mut Rec) -> R) -> Option<R> {
        let mut slot = self.rec.borrow_mut();
        slot.as_mut().filter(|r| r.ticket == ticket).map(act)
    }

    /// Stores a window of the recording; gives it back when the recording is gone.
    fn put_rec<V>(
        &self,
        ticket: u64,
        place: impl FnOnce(&mut Rec) -> &mut Option<Slot<V>>,
        slot: Slot<V>,
    ) -> std::result::Result<(), Slot<V>> {
        let mut held = self.rec.borrow_mut();
        match held.as_mut().filter(|r| r.ticket == ticket) {
            Some(rec) => {
                *place(rec) = Some(slot);
                Ok(())
            }
            None => Err(slot),
        }
    }

    fn sync_rec(&self, cx: &mut App) {
        let t = self.t;
        let found = self.rec.borrow().as_ref().map(|r| {
            (
                Face::of(&r.session, t),
                r.session.live(),
                r.indicator.as_ref().map(|s| s.handle),
                r.spot.as_ref().map(|s| s.handle),
            )
        });
        let Some((face, live, indicator, spot)) = found else {
            return;
        };
        if let Some(handle) = indicator {
            let _ = handle.update(cx, |v, _, cx| v.set(face, cx));
        }
        if let Some(handle) = spot {
            let _ = handle.update(cx, |v, _, cx| v.set_live(live, cx));
        }
    }

    /// Follows a changed configuration or theme while a recording runs.
    pub(super) fn restyle_rec(&self, cx: &mut App) {
        let found = self.rec.borrow().as_ref().map(|r| {
            (
                r.session.req().kind,
                r.indicator.as_ref().map(|s| s.handle),
                r.spot.as_ref().map(|s| s.handle),
            )
        });
        let Some((kind, indicator, spot)) = found else {
            return;
        };
        let (mode, strength) = {
            let config = self.config.borrow();
            (config.highlight(kind), config.dim(kind))
        };
        let theme = self.theme.borrow().clone();
        if let Some(handle) = indicator {
            let theme = theme.clone();
            let _ = handle.update(cx, |v, _, cx| v.set_theme(theme, cx));
        }
        if let Some(handle) = spot {
            let _ = handle.update(cx, |v, _, cx| v.restyle(mode, strength, theme, cx));
        }
    }

    pub(super) fn record(self: &Rc<Self>, req: RecordRequest, cx: &mut App) {
        if self.recording() || self.scrolling() {
            return;
        }
        let ticket = self.rec_gen.get() + 1;
        self.rec_gen.set(ticket);
        let wait = if req.delay > 0 { SECOND } else { START_DELAY };
        self.rec.replace(Some(Rec {
            ticket,
            session: Session::new(req.clone()),
            indicator: None,
            spot: None,
            file: None,
            thumb: None,
        }));
        self.refresh_menu();
        let this = self.clone();
        cx.spawn(async move |cx| {
            this.open_rec_windows(ticket, &req, cx).await;
            loop {
                cx.background_executor().timer(wait).await;
                let Some(tick) = this.with_rec(ticket, |r| r.session.tick()) else {
                    return;
                };
                cx.update(|cx| this.sync_rec(cx));
                match tick {
                    Tick::Shown => {}
                    Tick::Begin => break,
                    Tick::Idle => return,
                }
            }
            this.begin_rec(ticket, req, cx).await;
        })
        .detach();
    }

    async fn open_rec_windows(
        self: &Rc<Self>,
        ticket: u64,
        req: &RecordRequest,
        cx: &mut AsyncApp,
    ) {
        let Some(stage) = Stage::find(&req.output.name, cx) else {
            screepy_core::log_warn!("display {} has no window target", req.output.name);
            return;
        };
        let (display, bounds) = stage.home();
        let screen = (req.output.width, req.output.height);
        let theme = cx.update(|cx| self.refresh_theme(cx));
        let t = self.t;

        let hole = record::spot(&req.area, req.k);
        if !req.full && record::spot_shows(&hole, screen) {
            let (mode, strength) = {
                let config = self.config.borrow();
                (config.highlight(req.kind), config.dim(req.kind))
            };
            let look = Look {
                hole,
                mode,
                strength,
                live: false,
            };
            let for_view = theme.clone();
            let opened = windows::cover(display, bounds, cx, move |cx| {
                cx.new(|_| SpotView::new(look, screen, for_view))
            })
            .await;
            match opened {
                Ok(slot) => {
                    if let Err(slot) = self.put_rec(ticket, |r| &mut r.spot, slot) {
                        cx.update(|cx| slot.close(cx));
                        return;
                    }
                }
                Err(e) => screepy_core::log_error!("cannot open the highlight window: {e:#}"),
            }
        }

        let Some(face) = self.with_rec(ticket, |r| Face::of(&r.session, t)) else {
            return;
        };
        let room = view::window_size(&theme, t, face.mic.is_some());
        let bar = (room.0 - 2.0 * view::MARGIN, room.1 - 2.0 * view::MARGIN);
        let (display, origin) = stage.seat(screen, &req.shown(), bar);
        let weak = Rc::downgrade(self);
        let on_act: view::OnAct = Rc::new(move |act, cx| {
            if let Some(this) = weak.upgrade() {
                match act {
                    Act::Stop => this.stop_rec(cx),
                    Act::Mic => this.toggle_mic(cx),
                }
            }
        });
        let opened = windows::bar(view::options(display, origin, room), cx, move |_, cx| {
            cx.new(|_| IndicatorView::new(face, theme, on_act))
        })
        .await;
        match opened {
            Ok(slot) => {
                let stale = self.put_rec(ticket, |r| &mut r.indicator, slot);
                cx.update(|cx| match stale {
                    Err(slot) => slot.close(cx),
                    Ok(()) => self.sync_rec(cx),
                });
            }
            Err(e) => screepy_core::log_error!("cannot open the recording indicator: {e:#}"),
        }
    }

    async fn begin_rec(self: &Rc<Self>, ticket: u64, req: RecordRequest, cx: &mut AsyncApp) {
        let t = self.t;
        let config = self.config.borrow().clone();
        let shape = record::shape(&req, &config);
        let Some(hide) = self.with_rec(ticket, |r| r.numbers()) else {
            return;
        };
        let spec = target_of(&req, &config, t).and_then(|path| spec_of(&req, &shape, path, hide));
        let spec = match spec {
            Ok(spec) => spec,
            Err(e) => {
                cx.update(|cx| {
                    self.end_rec(cx);
                    self.fail(t.rec_failed, &e, cx);
                });
                return;
            }
        };
        let file = spec.path.clone();
        self.with_rec(ticket, |r| r.file = Some(file.clone()));
        screepy_core::log_info!(
            "recording {}x{} at {} fps to {}",
            spec.size.0,
            spec.size.1,
            spec.fps,
            file.display()
        );
        let crop = (req.crop.w, req.crop.h);
        let launched = cx
            .background_executor()
            .spawn(async move { launch(spec, crop) })
            .await;
        let launched = match launched {
            Ok(launched) => launched,
            Err(e) => {
                cx.update(|cx| {
                    if self.rec_ticket() == Some(ticket) {
                        self.end_rec(cx);
                    }
                    self.fail(t.rec_failed, &e, cx);
                });
                return;
            }
        };
        let stop_now = self.with_rec(ticket, |r| {
            for loss in launched.losses {
                match loss {
                    Loss::Mic(why) => r.session.mic_lost(why),
                    Loss::Sound(why) => r.session.muted(why),
                }
            }
            r.thumb = launched.thumb.clone();
            (r.session.started(), r.session.mic().on())
        });
        let Some((stop_now, mic_on)) = stop_now else {
            // The recording was dropped while the stream was starting.
            cx.background_executor()
                .spawn(async move {
                    let _ = Sys::record_stop();
                    let _ = std::fs::remove_file(file);
                })
                .detach();
            return;
        };
        // A click on the microphone button while the stream was starting.
        if !mic_on {
            Sys::record_mic(false);
        }
        cx.update(|cx| {
            self.sync_rec(cx);
            if stop_now {
                self.stop_rec(cx);
            }
        });
        loop {
            cx.background_executor().timer(SECOND).await;
            match self.with_rec(ticket, |r| r.session.tick()) {
                Some(Tick::Shown) => cx.update(|cx| self.sync_rec(cx)),
                _ => return,
            }
        }
    }

    pub(super) fn toggle_mic(&self, cx: &mut App) {
        let changed = self.rec.borrow_mut().as_mut().and_then(|r| {
            let on = r.session.toggle_mic()?;
            Some((on, r.session.phase() == Phase::Recording))
        });
        if let Some((on, live)) = changed {
            // Before the stream runs, `begin_rec` applies the choice.
            if live {
                Sys::record_mic(on);
            }
            self.sync_rec(cx);
        }
    }

    /// Closes the recording's windows and forgets it.
    fn end_rec(&self, cx: &mut App) -> Option<Rec> {
        let rec = self.rec.take()?;
        rec.close(cx);
        self.refresh_menu();
        Some(rec)
    }

    /// `cancel` drops a recording that is still counting down; a running one keeps going.
    pub(super) fn cancel_countdown(self: &Rc<Self>, cx: &mut App) {
        let counting = self
            .rec
            .borrow()
            .as_ref()
            .is_some_and(|r| r.session.phase() == Phase::Countdown);
        if counting {
            self.stop_rec(cx);
        }
    }

    pub(super) fn stop_rec(self: &Rc<Self>, cx: &mut App) {
        let found = self
            .rec
            .borrow_mut()
            .as_mut()
            .map(|r| (r.ticket, r.session.stop()));
        let Some((ticket, stop)) = found else {
            return;
        };
        match stop {
            Stop::Nothing => {}
            Stop::End => {
                screepy_core::log_info!("{}", record::STOPPED_EARLY);
                self.end_rec(cx);
            }
            Stop::Interrupt => {
                let spot = self.with_rec(ticket, |r| {
                    r.session.exited();
                    r.spot.take()
                });
                if let Some(Some(spot)) = spot {
                    spot.close(cx);
                }
                self.sync_rec(cx);
                let this = self.clone();
                cx.spawn(async move |cx| {
                    let done = cx
                        .background_executor()
                        .spawn(async { Sys::record_stop() })
                        .await;
                    cx.update(|cx| this.finish_rec(ticket, done, cx));
                })
                .detach();
            }
        }
    }

    fn finish_rec(self: &Rc<Self>, ticket: u64, done: Result<Recorded>, cx: &mut App) {
        if self.rec_ticket() != Some(ticket) {
            return;
        }
        let Some(mut rec) = self.end_rec(cx) else {
            return;
        };
        let t = self.t;
        let file = rec.file.take();
        let done = done.and_then(|recorded| {
            let file = file
                .clone()
                .ok_or_else(|| anyhow!("the recording has no file"))?;
            if recorded.frames == 0 {
                return Err(anyhow!("nothing was recorded"));
            }
            Ok((file, recorded))
        });
        let (file, recorded) = match done {
            Ok(found) => found,
            Err(e) => {
                if let Some(file) = file {
                    let _ = std::fs::remove_file(file);
                }
                self.fail(t.rec_failed, &e, cx);
                return;
            }
        };
        log_saved(&file, &recorded);
        let req = rec.session.req().clone();
        if req.kind == Kind::Video && req.mic && rec.session.mic().on() && recorded.mic == 0 {
            rec.session
                .mic_lost("the microphone delivered no sound".to_owned());
        }
        if let Err(e) = self.copy(&screepy_core::clipboard::Clip::File(file.clone()), true) {
            self.fail(t.failed, &e, cx);
        }
        let mut result = ShotResult::new(if req.kind == Kind::Gif {
            ResultKind::Gif
        } else {
            ResultKind::Video
        });
        result.image = rec.thumb.take();
        result.file = Some(file);
        result.what = format!("{} · {}", t.kind(req.kind), files::clock());
        result.dims = record::clock(rec.session.elapsed());
        result.area = Some(Area {
            output: req.output.name.clone(),
            rect: req.area,
        });
        self.remember(&result, false, recorded.millis, cx);
        self.show_card(result, cx);
        if let Some((headline, why)) = rec.session.notice(t) {
            self.notify(headline, &notify::with_hint(&why, t.log_hint), cx);
        }
    }

    /// The system ended the stream by itself: keep what was recorded.
    pub(super) fn stream_ended(self: &Rc<Self>, cx: &mut App) {
        let live = self
            .rec
            .borrow()
            .as_ref()
            .is_some_and(|r| r.session.phase() == Phase::Recording);
        if live {
            self.stop_rec(cx);
        }
    }

    /// Finishes the file before the daemon goes away.
    pub(super) fn shutdown_rec(&self, cx: &mut App) -> bool {
        let Some(mut rec) = self.end_rec(cx) else {
            return false;
        };
        if rec.session.phase() != Phase::Recording {
            return false;
        }
        let file = rec.file.take();
        let recorded = match Sys::record_stop() {
            Ok(recorded) => recorded,
            Err(e) => {
                screepy_core::log_error!("{e:#}");
                return false;
            }
        };
        let Some(file) = file else {
            return false;
        };
        if recorded.frames == 0 {
            let _ = std::fs::remove_file(file);
            screepy_core::log_info!("the recording was ended by quitting, nothing was recorded");
            return false;
        }
        log_saved(&file, &recorded);
        screepy_core::log_info!("the recording was ended by quitting");
        if let Err(e) = self.copy(&screepy_core::clipboard::Clip::File(file.clone()), true) {
            screepy_core::log_error!("{e:#}");
        }
        let words = if rec.session.req().kind == Kind::Gif {
            self.t.gif_saved
        } else {
            self.t.video_saved
        };
        self.notify(notify::headline(words), &file.display().to_string(), cx);
        let mut result = ShotResult::new(if rec.session.req().kind == Kind::Gif {
            ResultKind::Gif
        } else {
            ResultKind::Video
        });
        result.image = rec.thumb.take();
        result.what = format!(
            "{} · {}",
            self.t.kind(rec.session.req().kind),
            files::clock()
        );
        result.dims = record::clock(rec.session.elapsed());
        result.file = Some(file);
        self.remember_now(&result, recorded.millis);
        true
    }
}

fn log_saved(file: &Path, recorded: &Recorded) {
    screepy_core::log_info!(
        "saved {} ({} frames, {} dropped, {} sound and {} microphone buffers, {} ms)",
        file.display(),
        recorded.frames,
        recorded.dropped,
        recorded.audio,
        recorded.mic,
        recorded.millis
    );
}
