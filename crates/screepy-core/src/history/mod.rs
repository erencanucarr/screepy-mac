use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use image::RgbaImage;
use serde::{Deserialize, Serialize};

use crate::files;
use crate::geom::Rect;
use crate::i18n::{Strings, Word};
use crate::pins::load;
use crate::result_card::thumb;
use crate::shot::{Area, ResultKind, ShotResult};

pub mod panel;
pub mod resize;
pub mod time;

pub const DIR: &str = "history";
pub const INDEX: &str = "index.json";
pub const VERSION: u32 = 1;
pub const MAX_ENTRIES: usize = 200;
pub const SWEEP_SECS: u64 = 300;
pub const THUMB_W: f64 = 208.0;
pub const THUMB_H: f64 = 128.0;
pub const THUMB_DENSITY: f64 = 2.0;
pub const SHARP_STEP: f64 = 0.5;
pub const SHARP_MOST: f64 = 8.0;
const CLOCK_SLACK: i64 = 300;
const SEP: &str = " · ";

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

pub fn density(scale: f64, backing: f64) -> f64 {
    let wanted = scale * backing.max(1.0);
    if !wanted.is_finite() || wanted <= THUMB_DENSITY {
        return THUMB_DENSITY;
    }
    ((wanted / SHARP_STEP).ceil() * SHARP_STEP).min(SHARP_MOST)
}

pub fn sharper(image: &RgbaImage, density: f64, have: u32) -> Option<RgbaImage> {
    let sharp = thumb::shrink_to(image, (THUMB_W, THUMB_H), density.clamp(1.0, SHARP_MOST));
    (sharp.width() > have).then_some(sharp)
}

pub fn dir() -> Option<PathBuf> {
    files::data_dir().map(|d| d.join(DIR))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Photo,
    Copy,
    Scroll,
    Video,
    Gif,
}

impl Kind {
    pub const ALL: [Kind; 5] = [
        Kind::Photo,
        Kind::Copy,
        Kind::Scroll,
        Kind::Video,
        Kind::Gif,
    ];

    pub fn of(result: ResultKind, scroll: bool) -> Option<Kind> {
        match result {
            ResultKind::Photo if scroll => Some(Kind::Scroll),
            ResultKind::Photo => Some(Kind::Photo),
            ResultKind::Copy => Some(Kind::Copy),
            ResultKind::Video => Some(Kind::Video),
            ResultKind::Gif => Some(Kind::Gif),
            ResultKind::Text | ResultKind::Qr => None,
        }
    }

    pub fn result(self) -> ResultKind {
        match self {
            Kind::Photo | Kind::Scroll => ResultKind::Photo,
            Kind::Copy => ResultKind::Copy,
            Kind::Video => ResultKind::Video,
            Kind::Gif => ResultKind::Gif,
        }
    }

    pub fn badge(self) -> Option<&'static str> {
        match self {
            Kind::Photo => None,
            Kind::Copy => Some("copy"),
            Kind::Scroll => Some("scroll"),
            Kind::Video => Some("record"),
            Kind::Gif => Some("gif"),
        }
    }

    pub fn timed(self) -> bool {
        matches!(self, Kind::Video | Kind::Gif)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    All,
    Screenshots,
    Videos,
    Gifs,
}

impl Filter {
    pub const ALL: [Filter; 4] = [
        Filter::All,
        Filter::Screenshots,
        Filter::Videos,
        Filter::Gifs,
    ];

    pub fn index(self) -> usize {
        match self {
            Filter::All => 0,
            Filter::Screenshots => 1,
            Filter::Videos => 2,
            Filter::Gifs => 3,
        }
    }

    pub fn admits(self, kind: Kind) -> bool {
        match self {
            Filter::All => true,
            Filter::Screenshots => matches!(kind, Kind::Photo | Kind::Copy | Kind::Scroll),
            Filter::Videos => kind == Kind::Video,
            Filter::Gifs => kind == Kind::Gif,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct App {
    pub bundle: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    pub kind: Kind,
    pub at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumb: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub still: Option<String>,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    #[serde(default)]
    pub bytes: u64,
    #[serde(default)]
    pub millis: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub what: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub word: Option<Word>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub dims: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<App>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub screen: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area: Option<[f64; 4]>,
}

impl Entry {
    fn own_names(&self) -> impl Iterator<Item = &str> {
        [&self.kept, &self.thumb, &self.still]
            .into_iter()
            .filter_map(|name| name.as_deref())
    }

    pub fn label(&self, t: &Strings) -> String {
        let (head, rest) = match self.what.split_once(SEP) {
            Some((head, rest)) => (head, Some(rest)),
            None => (self.what.as_str(), None),
        };
        let Some(word) = self.word.or_else(|| Word::find(head)) else {
            return self.what.clone();
        };
        match rest {
            Some(rest) => format!("{}{SEP}{rest}", t.word(word)),
            None => t.word(word).to_owned(),
        }
    }

    pub fn size_text(&self) -> String {
        if self.width > 0 && self.height > 0 {
            crate::deliver::dims(self.width, self.height)
        } else {
            String::new()
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct New {
    pub kind: Option<Kind>,
    pub file: Option<PathBuf>,
    pub keep: Option<PathBuf>,
    pub still: Option<PathBuf>,
    pub size: (u32, u32),
    pub millis: u64,
    pub what: String,
    pub dims: String,
    pub app: Option<App>,
    pub screen: String,
    pub area: Option<Rect>,
}

impl New {
    pub fn of(result: &ShotResult, scroll: bool) -> Option<New> {
        let kind = Kind::of(result.kind, scroll)?;
        let file = result.file.clone()?;
        let still = result.image.clone().filter(|image| *image != file);
        let (file, keep) = if kind == Kind::Copy {
            (None, Some(file))
        } else {
            (Some(file), None)
        };
        Some(New {
            kind: Some(kind),
            file,
            keep,
            still: still.filter(|_| kind.timed()),
            what: result.what.clone(),
            dims: result.dims.clone(),
            screen: result
                .area
                .as_ref()
                .map(|a| a.output.clone())
                .unwrap_or_default(),
            area: result.area.as_ref().map(|a| a.rect),
            ..New::default()
        })
    }
}

#[derive(Serialize, Deserialize)]
struct Index {
    version: u32,
    entries: Vec<Entry>,
}

fn plain(name: &str) -> bool {
    !name.is_empty()
        && name != INDEX
        && !name.starts_with('.')
        && Path::new(name).file_name() == Some(OsStr::new(name))
}

fn extension(path: &Path, fallback: &str) -> String {
    path.extension()
        .and_then(OsStr::to_str)
        .filter(|e| !e.is_empty() && e.len() <= 5 && e.chars().all(|c| c.is_ascii_alphanumeric()))
        .map_or_else(|| fallback.to_owned(), str::to_ascii_lowercase)
}

fn parse(text: &str) -> Result<Vec<Entry>> {
    let index: Index = serde_json::from_str(text)?;
    let mut entries = index.entries;
    for entry in &mut entries {
        for name in [&mut entry.kept, &mut entry.thumb, &mut entry.still] {
            if name.as_deref().is_some_and(|n| !plain(n)) {
                *name = None;
            }
        }
    }
    entries.retain(|e| plain(&e.id) && (e.file.is_some() || e.kept.is_some()));
    entries.sort_by_key(|e| std::cmp::Reverse(e.at));
    Ok(entries)
}

#[derive(Debug)]
pub struct Store {
    dir: PathBuf,
    entries: Vec<Entry>,
}

impl Store {
    pub fn open(dir: PathBuf) -> Store {
        let path = dir.join(INDEX);
        let entries = match std::fs::read_to_string(&path) {
            Ok(text) => parse(&text).unwrap_or_else(|e| {
                crate::log_warn!("history: ignoring {}: {e}", path.display());
                Vec::new()
            }),
            Err(_) => Vec::new(),
        };
        Store { dir, entries }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn find(&self, id: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.id == id)
    }

    fn own(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    pub fn thumb(&self, entry: &Entry) -> Option<PathBuf> {
        entry.thumb.as_deref().map(|name| self.own(name))
    }

    pub fn target(&self, entry: &Entry) -> Option<PathBuf> {
        let path = match (&entry.file, &entry.kept) {
            (Some(file), _) => file.clone(),
            (None, Some(kept)) => self.own(kept),
            (None, None) => return None,
        };
        path.is_file().then_some(path)
    }

    pub fn picture(&self, entry: &Entry) -> Option<PathBuf> {
        let still = entry
            .still
            .as_deref()
            .map(|name| self.own(name))
            .filter(|p| p.is_file());
        still.or_else(|| self.target(entry).filter(|_| entry.kind != Kind::Video))
    }

    pub fn present(&self, entry: &Entry) -> bool {
        self.target(entry).is_some()
    }

    pub fn result(&self, entry: &Entry, t: &Strings) -> Option<ShotResult> {
        let target = self.target(entry)?;
        let still = entry
            .still
            .as_deref()
            .map(|name| self.own(name))
            .filter(|p| p.is_file());
        let mut result = ShotResult::new(entry.kind.result());
        result.image = if entry.kind.timed() {
            still
        } else {
            Some(target.clone())
        };
        result.file = Some(target);
        result.what = entry.label(t);
        result.dims.clone_from(&entry.dims);
        result.area = entry
            .area
            .filter(|_| !entry.screen.is_empty())
            .map(|[x, y, w, h]| Area {
                output: entry.screen.clone(),
                rect: Rect::new(x, y, w, h),
            });
        result.restored = true;
        Some(result)
    }

    fn save(&self) -> Result<()> {
        std::fs::create_dir_all(&self.dir)
            .with_context(|| format!("cannot create {}", self.dir.display()))?;
        let index = Index {
            version: VERSION,
            entries: self.entries.clone(),
        };
        let text = serde_json::to_string_pretty(&index)?;
        files::write_atomic(&self.dir.join(INDEX), text.as_bytes())
    }

    fn fresh_id(&self, now_ms: i64) -> String {
        (0u32..)
            .map(|n| format!("{now_ms}-{n}"))
            .find(|id| self.find(id).is_none())
            .unwrap_or_else(|| now_ms.to_string())
    }

    fn drop_files(&self, entry: &Entry) {
        for name in entry.own_names().filter(|n| plain(n)) {
            let _ = std::fs::remove_file(self.own(name));
        }
    }

    pub fn add(&mut self, new: New, now_ms: i64) -> Result<Entry> {
        let kind = new.kind.context("the capture has no kind")?;
        std::fs::create_dir_all(&self.dir)
            .with_context(|| format!("cannot create {}", self.dir.display()))?;
        let id = self.fresh_id(now_ms);
        let mut entry = Entry {
            id: id.clone(),
            kind,
            at: now_ms.div_euclid(1000),
            file: new.file.clone(),
            kept: None,
            thumb: None,
            still: None,
            width: new.size.0,
            height: new.size.1,
            bytes: 0,
            millis: new.millis,
            word: Word::find(new.what.split(SEP).next().unwrap_or_default()),
            what: new.what,
            dims: new.dims,
            app: new.app,
            screen: new.screen,
            area: new.area.map(|r| [r.x, r.y, r.w, r.h]),
        };
        if let Some(source) = &new.keep {
            let name = format!("{id}.{}", extension(source, "png"));
            std::fs::copy(source, self.own(&name))
                .with_context(|| format!("cannot keep a copy of {}", source.display()))?;
            entry.kept = Some(name);
        }
        if entry.file.is_none() && entry.kept.is_none() {
            anyhow::bail!("the capture has no file");
        }
        if let Some(source) = &new.still {
            let name = format!("{id}-still.{}", extension(source, "png"));
            if std::fs::copy(source, self.own(&name)).is_ok() {
                entry.still = Some(name);
            }
        }
        let picture = new
            .still
            .as_deref()
            .or(new.keep.as_deref())
            .or(new.file.as_deref().filter(|_| kind != Kind::Video));
        if let Some(image) = picture.and_then(|p| load::first_frame(p).ok()) {
            if entry.width == 0 || entry.height == 0 {
                (entry.width, entry.height) = image.dimensions();
            }
            let small = thumb::shrink_to(&image, (THUMB_W, THUMB_H), THUMB_DENSITY);
            let name = format!("{id}-thumb.png");
            if files::write_png(&self.own(&name), &small).is_ok() {
                entry.thumb = Some(name);
            }
        }
        entry.bytes = self
            .target(&entry)
            .and_then(|p| std::fs::metadata(p).ok())
            .map_or(0, |m| m.len());
        self.entries.insert(0, entry.clone());
        while self.entries.len() > MAX_ENTRIES {
            if let Some(old) = self.entries.pop() {
                self.drop_files(&old);
            }
        }
        self.save()?;
        Ok(entry)
    }

    fn drop_where(&mut self, doomed: impl Fn(&Entry) -> bool) -> usize {
        let (gone, kept): (Vec<Entry>, Vec<Entry>) = std::mem::take(&mut self.entries)
            .into_iter()
            .partition(doomed);
        self.entries = kept;
        for entry in &gone {
            self.drop_files(entry);
        }
        if !gone.is_empty()
            && let Err(e) = self.save()
        {
            crate::log_warn!("history: {e:#}");
        }
        gone.len()
    }

    pub fn remove(&mut self, id: &str) -> bool {
        self.drop_where(|e| e.id == id) > 0
    }

    pub fn forget_file(&mut self, path: &Path) -> usize {
        let kept_here = path.parent() == Some(self.dir.as_path());
        let name = path.file_name().and_then(OsStr::to_str);
        self.drop_where(|e| {
            e.file.as_deref() == Some(path) || (kept_here && e.kept.as_deref() == name)
        })
    }

    pub fn clear(&mut self) -> usize {
        let removed = self.drop_where(|_| true);
        self.sweep();
        removed
    }

    pub fn prune(&mut self, now: i64, hours: u32) -> usize {
        if hours == 0 {
            return self.clear();
        }
        let mut moved = false;
        for entry in &mut self.entries {
            if entry.at > now + CLOCK_SLACK {
                entry.at = now;
                moved = true;
            }
        }
        if moved {
            self.entries.sort_by_key(|e| std::cmp::Reverse(e.at));
        }
        let removed = self.drop_where(|e| time::expired(now, e.at, hours));
        if moved
            && removed == 0
            && let Err(e) = self.save()
        {
            crate::log_warn!("history: {e:#}");
        }
        self.sweep();
        removed
    }

    pub fn sweep(&self) -> usize {
        let Ok(found) = std::fs::read_dir(&self.dir) else {
            return 0;
        };
        let mut removed = 0;
        for file in found.flatten() {
            let name = file.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            let ours = name.split(['-', '.']).next().is_some_and(|stamp| {
                !stamp.is_empty() && stamp.chars().all(|c| c.is_ascii_digit())
            });
            let used = self
                .entries
                .iter()
                .any(|e| e.own_names().any(|own| own == name));
            let is_file = file.file_type().is_ok_and(|t| t.is_file());
            if ours && !used && is_file && std::fs::remove_file(file.path()).is_ok() {
                removed += 1;
            }
        }
        removed
    }
}

#[cfg(test)]
mod tests {
    use image::Rgba;

    use super::*;
    use crate::i18n::{EN, TR};

    struct Bench {
        root: PathBuf,
        store: Store,
    }

    impl Drop for Bench {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn bench(name: &str) -> Bench {
        let root =
            std::env::temp_dir().join(format!("screepy-history-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("user")).unwrap();
        let store = Store::open(root.join("store"));
        Bench { root, store }
    }

    fn picture(dir: &Path, name: &str, w: u32, h: u32) -> PathBuf {
        let path = dir.join(name);
        RgbaImage::from_pixel(w, h, Rgba([40, 90, 160, 255]))
            .save(&path)
            .unwrap();
        path
    }

    fn saved(b: &Bench, name: &str) -> New {
        New {
            kind: Some(Kind::Photo),
            file: Some(picture(&b.root.join("user"), name, 640, 400)),
            what: "Region · 10:00".into(),
            dims: "640 × 400".into(),
            screen: "Built-in".into(),
            area: Some(Rect::new(10.0, 20.0, 320.0, 200.0)),
            app: Some(App {
                bundle: "com.apple.Safari".into(),
                name: "Safari".into(),
            }),
            ..New::default()
        }
    }

    fn copied(b: &Bench, name: &str) -> New {
        New {
            kind: Some(Kind::Copy),
            keep: Some(picture(&b.root.join("user"), name, 300, 100)),
            dims: "300 × 100".into(),
            ..New::default()
        }
    }

    fn files_in(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .map(|d| {
                d.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }

    const HOUR: i64 = 3600;

    #[test]
    fn a_saved_capture_is_referenced_and_gets_a_thumbnail() {
        let mut b = bench("saved");
        let new = saved(&b, "a.png");
        let file = new.file.clone().unwrap();
        let entry = b.store.add(new, 5_000_123).unwrap();
        assert_eq!(entry.at, 5000);
        assert_eq!(entry.id, "5000123-0");
        assert_eq!(entry.file.as_deref(), Some(file.as_path()));
        assert_eq!(entry.kept, None);
        assert_eq!((entry.width, entry.height), (640, 400));
        assert_eq!(entry.size_text(), "640 × 400");
        assert_eq!(entry.bytes, std::fs::metadata(&file).unwrap().len());
        let thumb = b.store.thumb(&entry).unwrap();
        let small = image::open(&thumb).unwrap();
        assert_eq!((small.width(), small.height()), (410, 256));
        assert_eq!(b.store.target(&entry), Some(file.clone()));
        assert_eq!(
            files_in(b.store.dir()),
            ["5000123-0-thumb.png", "index.json"]
        );
        let again = Store::open(b.store.dir().to_owned());
        assert_eq!(again.entries(), [entry]);
    }

    #[test]
    fn a_copy_only_capture_keeps_its_own_file() {
        let mut b = bench("copied");
        let new = copied(&b, "screepy-clip-1.png");
        let scratch = new.keep.clone().unwrap();
        let entry = b.store.add(new, 1_000).unwrap();
        assert_eq!(entry.file, None);
        let kept = b.store.target(&entry).unwrap();
        assert_eq!(kept.parent(), Some(b.store.dir()));
        std::fs::remove_file(&scratch).unwrap();
        assert!(b.store.present(&entry));
        let result = b.store.result(&entry, &EN).unwrap();
        assert_eq!(result.kind, ResultKind::Copy);
        assert_eq!(result.file.as_deref(), Some(kept.as_path()));
        assert_eq!(result.image.as_deref(), Some(kept.as_path()));
        assert!(result.restored);
        assert_eq!(result.dims, "300 × 100");
        assert_eq!(result.area, None);
        assert!(b.store.remove(&entry.id));
        assert!(!kept.exists());
        assert_eq!(files_in(b.store.dir()), ["index.json"]);
    }

    #[test]
    fn a_recording_keeps_its_still_and_restores_with_it() {
        let mut b = bench("video");
        let user = b.root.join("user");
        let movie = user.join("clip.mp4");
        std::fs::write(&movie, b"not really a movie").unwrap();
        let still = picture(&user, "screepy-rec-thumb-1.png", 800, 450);
        let new = New {
            kind: Some(Kind::Video),
            file: Some(movie.clone()),
            still: Some(still.clone()),
            size: (1600, 900),
            millis: 12_300,
            dims: "0:12".into(),
            screen: "Built-in".into(),
            area: Some(Rect::new(0.0, 0.0, 800.0, 450.0)),
            ..New::default()
        };
        let entry = b.store.add(new, 77_000).unwrap();
        assert_eq!((entry.width, entry.height), (1600, 900));
        assert_eq!(entry.bytes, 18);
        assert!(entry.thumb.is_some());
        std::fs::remove_file(&still).unwrap();
        let result = b.store.result(&entry, &EN).unwrap();
        assert_eq!(result.kind, ResultKind::Video);
        assert_eq!(result.file.as_deref(), Some(movie.as_path()));
        let image = result.image.unwrap();
        assert_eq!(image.parent(), Some(b.store.dir()));
        assert!(image.is_file());
        assert_eq!(
            result.area,
            Some(Area {
                output: "Built-in".into(),
                rect: Rect::new(0.0, 0.0, 800.0, 450.0)
            })
        );
        let bare = New {
            kind: Some(Kind::Video),
            file: Some(movie.clone()),
            ..New::default()
        };
        let plain = b.store.add(bare, 78_000).unwrap();
        assert_eq!(plain.thumb, None);
        assert_eq!(b.store.result(&plain, &EN).unwrap().image, None);
    }

    #[test]
    fn a_larger_card_asks_for_more_pixels_in_steps() {
        assert_eq!(density(1.0, 2.0), THUMB_DENSITY);
        assert_eq!(density(0.8, 2.0), THUMB_DENSITY);
        assert_eq!(density(2.5, 1.0), 2.5);
        assert_eq!(density(1.0, 1.0), THUMB_DENSITY);
        assert_eq!(density(1.01, 2.0), 2.5);
        assert_eq!(density(1.5, 2.0), 3.0);
        assert_eq!(density(1.6, 2.0), 3.5);
        assert_eq!(density(2.5, 2.0), 5.0);
        assert_eq!(density(2.5, 3.0), 7.5);
        assert_eq!(density(2.5, 4.0), SHARP_MOST);
        assert_eq!(density(f64::NAN, 2.0), THUMB_DENSITY);
        assert_eq!(density(2.5, 0.0), 2.5);
    }

    #[test]
    fn a_sharper_picture_has_the_shape_of_the_thumbnail() {
        let screen = RgbaImage::from_pixel(2880, 1800, Rgba([40, 90, 160, 255]));
        let small = thumb::shrink_to(&screen, (THUMB_W, THUMB_H), THUMB_DENSITY);
        assert_eq!(small.dimensions(), (410, 256));
        let most = sharper(&screen, 5.0, small.width()).unwrap();
        assert_eq!(most.dimensions(), (1025, 640));
        let some = sharper(&screen, 3.0, small.width()).unwrap();
        assert_eq!(some.dimensions(), (615, 384));
        assert!(sharper(&screen, 5.0, most.width()).is_none());
        assert!(sharper(&screen, 3.0, most.width()).is_none());
        assert!(sharper(&screen, THUMB_DENSITY, small.width()).is_none());

        let window = RgbaImage::from_pixel(640, 400, Rgba([40, 90, 160, 255]));
        let small = thumb::shrink_to(&window, (THUMB_W, THUMB_H), THUMB_DENSITY);
        assert_eq!(small.dimensions(), (410, 256));
        let whole = sharper(&window, 5.0, small.width()).unwrap();
        assert_eq!(whole.dimensions(), (640, 400));
        assert!(sharper(&window, 5.0, whole.width()).is_none());

        let tiny = RgbaImage::from_pixel(300, 100, Rgba([40, 90, 160, 255]));
        let small = thumb::shrink_to(&tiny, (THUMB_W, THUMB_H), THUMB_DENSITY);
        assert_eq!(small.dimensions(), (300, 100));
        assert!(sharper(&tiny, 5.0, small.width()).is_none());

        let tall = RgbaImage::from_pixel(1200, 9000, Rgba([40, 90, 160, 255]));
        let small = thumb::shrink_to(&tall, (THUMB_W, THUMB_H), THUMB_DENSITY);
        let sharp = sharper(&tall, 5.0, small.width()).unwrap();
        assert_eq!(small.dimensions(), (192, 256));
        assert_eq!(sharp.dimensions(), (480, 640));
    }

    #[test]
    fn the_picture_of_a_capture_is_its_still_or_its_file() {
        let mut b = bench("picture");
        let user = b.root.join("user");
        let photo = b.store.add(saved(&b, "a.png"), 1_000).unwrap();
        assert_eq!(b.store.picture(&photo), photo.file);
        let copy = b.store.add(copied(&b, "b.png"), 2_000).unwrap();
        assert_eq!(
            b.store.picture(&copy),
            Some(b.store.dir().join(copy.kept.as_deref().unwrap()))
        );
        let movie = user.join("clip.mp4");
        std::fs::write(&movie, b"not really a movie").unwrap();
        let still = picture(&user, "still.png", 800, 450);
        let video = New {
            kind: Some(Kind::Video),
            file: Some(movie.clone()),
            still: Some(still.clone()),
            ..New::default()
        };
        let video = b.store.add(video, 3_000).unwrap();
        let kept = b.store.dir().join(video.still.as_deref().unwrap());
        assert_eq!(b.store.picture(&video), Some(kept.clone()));
        std::fs::remove_file(&kept).unwrap();
        assert_eq!(b.store.picture(&video), None);
        let loop_file = picture(&user, "loop.gif", 320, 200);
        let gif = New {
            kind: Some(Kind::Gif),
            file: Some(loop_file.clone()),
            still: Some(still),
            ..New::default()
        };
        let gif = b.store.add(gif, 4_000).unwrap();
        let kept = b.store.dir().join(gif.still.as_deref().unwrap());
        assert_eq!(b.store.picture(&gif), Some(kept.clone()));
        std::fs::remove_file(&kept).unwrap();
        assert_eq!(b.store.picture(&gif), Some(loop_file));
        std::fs::remove_file(photo.file.as_deref().unwrap()).unwrap();
        assert_eq!(b.store.picture(&photo), None);

        let old = b.store.thumb(&copy).unwrap();
        let small = image::open(&old).unwrap().to_rgba8();
        let source = load::first_frame(&b.store.picture(&copy).unwrap()).unwrap();
        assert!(sharper(&source, 5.0, small.width()).is_none());
    }

    #[test]
    fn the_word_of_a_capture_is_kept_as_a_key_and_shown_in_the_language_in_use() {
        let mut b = bench("word");
        let mut new = saved(&b, "a.png");
        new.what = "alan · 18:55".into();
        let entry = b.store.add(new, 1_000).unwrap();
        assert_eq!(entry.word, Some(Word::Area));
        assert_eq!(entry.label(&EN), "area · 18:55");
        assert_eq!(entry.label(&TR), "alan · 18:55");
        assert_eq!(b.store.result(&entry, &EN).unwrap().what, "area · 18:55");
        assert_eq!(b.store.result(&entry, &TR).unwrap().what, "alan · 18:55");
        let json = serde_json::to_string(&entry).unwrap();
        assert!(json.contains("\"word\":\"area\""), "{json}");
        let again = Store::open(b.store.dir().to_path_buf());
        assert_eq!(again.entries()[0].word, Some(Word::Area));
        let bare = Entry {
            what: String::new(),
            ..entry.clone()
        };
        assert_eq!(bare.label(&TR), "alan");
        for word in Word::ALL {
            for from in [&EN, &TR] {
                assert_eq!(Word::find(from.word(word)), Some(word));
                let mut new = saved(&b, "b.png");
                new.what = format!("{} · 09:05", from.word(word));
                let entry = b.store.add(new, 3_000).unwrap();
                assert_eq!(entry.word, Some(word));
                assert_eq!(entry.label(&EN), format!("{} · 09:05", EN.word(word)));
                assert_eq!(entry.label(&TR), format!("{} · 09:05", TR.word(word)));
            }
        }
    }

    #[test]
    fn an_entry_from_an_older_index_is_worded_from_its_text() {
        let mut b = bench("old-word");
        let entry = b.store.add(saved(&b, "a.png"), 1_000).unwrap();
        assert_eq!(entry.word, None);
        assert_eq!(entry.label(&TR), "Region · 10:00");
        let old = Entry {
            what: "pencere · 07:30".into(),
            ..entry.clone()
        };
        let json = serde_json::to_string(&old).unwrap();
        assert!(!json.contains("\"word\""), "{json}");
        let old: Entry = serde_json::from_str(&json).unwrap();
        assert_eq!(old.word, None);
        assert_eq!(old.label(&EN), "window · 07:30");
        assert_eq!(old.label(&TR), "pencere · 07:30");
        for (what, english) in [
            ("ekran · 23:59", "screen · 23:59"),
            ("uzun · 08:00", "scroll · 08:00"),
            ("video · 08:00", "video · 08:00"),
            ("yazı", "text"),
            ("Ekran · 08:00", "Ekran · 08:00"),
            ("pencere 08:00", "pencere 08:00"),
            ("", ""),
        ] {
            let old = Entry {
                what: what.into(),
                ..entry.clone()
            };
            assert_eq!(old.label(&EN), english);
        }
    }

    #[test]
    fn results_map_to_entries() {
        let mut shot = ShotResult::new(ResultKind::Photo);
        assert!(New::of(&shot, false).is_none());
        shot.file = Some("/p/a.png".into());
        shot.image = Some("/p/a.png".into());
        shot.what = "Region".into();
        shot.area = Some(Area {
            output: "DP-1".into(),
            rect: Rect::new(1.0, 2.0, 3.0, 4.0),
        });
        let new = New::of(&shot, false).unwrap();
        assert_eq!(new.kind, Some(Kind::Photo));
        assert_eq!(new.file.as_deref(), Some(Path::new("/p/a.png")));
        assert_eq!((new.keep, new.still), (None, None));
        assert_eq!(new.screen, "DP-1");
        assert_eq!(new.area, Some(Rect::new(1.0, 2.0, 3.0, 4.0)));
        assert_eq!(New::of(&shot, true).unwrap().kind, Some(Kind::Scroll));
        shot.kind = ResultKind::Copy;
        let new = New::of(&shot, false).unwrap();
        assert_eq!(new.file, None);
        assert_eq!(new.keep.as_deref(), Some(Path::new("/p/a.png")));
        shot.kind = ResultKind::Gif;
        shot.image = Some("/tmp/still.png".into());
        let new = New::of(&shot, false).unwrap();
        assert_eq!(new.kind, Some(Kind::Gif));
        assert_eq!(new.still.as_deref(), Some(Path::new("/tmp/still.png")));
        for kind in [ResultKind::Text, ResultKind::Qr] {
            shot.kind = kind;
            assert!(New::of(&shot, false).is_none());
        }
        for kind in Kind::ALL {
            assert_eq!(Kind::of(kind.result(), kind == Kind::Scroll), Some(kind));
        }
    }

    #[test]
    fn pruning_drops_old_entries_and_never_the_users_files() {
        let mut b = bench("prune");
        let old = saved(&b, "old.png");
        let old_file = old.file.clone().unwrap();
        let old = b.store.add(old, 1_000_000).unwrap();
        let old_copy = b.store.add(copied(&b, "clip-a.png"), 1_000_000).unwrap();
        let old_kept = b.store.target(&old_copy).unwrap();
        let fresh = b.store.add(saved(&b, "new.png"), 80_000_000).unwrap();
        let now = 1_000 + 24 * HOUR;
        assert_eq!(b.store.prune(now - 1, 24), 0);
        assert_eq!(b.store.entries().len(), 3);
        assert_eq!(b.store.prune(now, 24), 2);
        assert_eq!(b.store.entries(), std::slice::from_ref(&fresh));
        assert!(old_file.is_file(), "the saved screenshot stays");
        assert!(!old_kept.exists());
        assert!(!b.store.thumb(&old).unwrap().exists());
        assert!(b.store.thumb(&fresh).unwrap().is_file());
        assert_eq!(Store::open(b.store.dir().to_owned()).entries(), [fresh]);
        assert_eq!(b.store.prune(now, 0), 1);
        assert!(b.store.is_empty());
        assert_eq!(files_in(b.store.dir()), ["index.json"]);
        assert_eq!(
            files_in(&b.root.join("user")),
            ["clip-a.png", "new.png", "old.png"]
        );
    }

    #[test]
    fn a_clock_set_back_does_not_keep_entries_forever() {
        let mut b = bench("clock");
        b.store.add(saved(&b, "a.png"), 900_000_000).unwrap();
        b.store.add(saved(&b, "b.png"), 1_100_000).unwrap();
        assert_eq!(b.store.prune(1_000, 24), 0);
        let ats: Vec<i64> = b.store.entries().iter().map(|e| e.at).collect();
        assert_eq!(ats, [1_100, 1_000]);
        assert_eq!(Store::open(b.store.dir().to_owned()).entries()[1].at, 1_000);
        assert_eq!(b.store.prune(1_000 + 24 * HOUR, 24), 1);
        assert_eq!(b.store.prune(1_100 + 24 * HOUR, 24), 1);
    }

    #[test]
    fn entries_are_newest_first_and_capped() {
        let mut b = bench("order");
        let file = picture(&b.root.join("user"), "a.png", 8, 8);
        for i in 0..(MAX_ENTRIES as i64 + 3) {
            let new = New {
                kind: Some(Kind::Copy),
                keep: Some(file.clone()),
                ..New::default()
            };
            b.store.add(new, i * 1000).unwrap();
        }
        assert_eq!(b.store.entries().len(), MAX_ENTRIES);
        assert_eq!(b.store.entries()[0].at, MAX_ENTRIES as i64 + 2);
        assert_eq!(b.store.entries().last().unwrap().at, 3);
        assert_eq!(files_in(b.store.dir()).len(), 2 * MAX_ENTRIES + 1);
        let same = b.store.add(saved(&b, "s.png"), 5_000).unwrap();
        assert_eq!(same.id, "5000-1");
    }

    #[test]
    fn removing_and_clearing_touch_only_the_store() {
        let mut b = bench("clear");
        let a = saved(&b, "a.png");
        let file = a.file.clone().unwrap();
        let a = b.store.add(a, 1_000).unwrap();
        let c = b.store.add(copied(&b, "c.png"), 2_000).unwrap();
        std::fs::write(b.store.dir().join("999-0-thumb.png"), b"orphan").unwrap();
        std::fs::write(b.store.dir().join("notes.txt"), b"mine").unwrap();
        assert!(!b.store.remove("nope"));
        assert!(b.store.remove(&a.id));
        assert!(file.is_file());
        assert_eq!(b.store.entries(), [c]);
        assert_eq!(b.store.clear(), 1);
        assert_eq!(files_in(b.store.dir()), ["index.json", "notes.txt"]);
        assert_eq!(files_in(&b.root.join("user")), ["a.png", "c.png"]);
        assert_eq!(b.store.clear(), 0);
    }

    #[test]
    fn a_deleted_capture_is_forgotten_by_its_file() {
        let mut b = bench("forget");
        let a = saved(&b, "a.png");
        let file = a.file.clone().unwrap();
        b.store.add(a, 1_000).unwrap();
        let c = b.store.add(copied(&b, "c.png"), 2_000).unwrap();
        let kept = b.store.target(&c).unwrap();
        assert_eq!(b.store.forget_file(Path::new("/elsewhere/a.png")), 0);
        assert_eq!(b.store.forget_file(&file), 1);
        assert_eq!(b.store.entries().len(), 1);
        assert_eq!(
            b.store
                .forget_file(&b.root.join("user").join(kept.file_name().unwrap())),
            0
        );
        assert_eq!(b.store.forget_file(&kept), 1);
        assert!(b.store.is_empty());
    }

    #[test]
    fn a_missing_file_makes_the_entry_unavailable_not_gone() {
        let mut b = bench("missing");
        let a = saved(&b, "a.png");
        let file = a.file.clone().unwrap();
        let a = b.store.add(a, 1_000).unwrap();
        std::fs::remove_file(&file).unwrap();
        assert!(!b.store.present(&a));
        assert!(b.store.result(&a, &EN).is_none());
        assert_eq!(b.store.entries().len(), 1);
        assert!(b.store.thumb(&a).unwrap().is_file());
    }

    #[test]
    fn a_tampered_index_cannot_point_outside_the_store() {
        let b = bench("tamper");
        let victim = b.root.join("user").join("victim.png");
        std::fs::write(&victim, b"keep me").unwrap();
        std::fs::create_dir_all(b.store.dir()).unwrap();
        let text = format!(
            r#"{{"version":1,"entries":[
                {{"id":"1-0","kind":"copy","at":1,"kept":"../user/victim.png","thumb":"/etc/hosts"}},
                {{"id":"2-0","kind":"photo","at":2,"file":{file:?},"thumb":"../user/victim.png","still":".hidden"}},
                {{"id":"../3","kind":"photo","at":3,"file":{file:?}}}
            ]}}"#,
            file = victim.to_string_lossy()
        );
        std::fs::write(b.store.dir().join(INDEX), text).unwrap();
        let mut store = Store::open(b.store.dir().to_owned());
        assert_eq!(store.entries().len(), 1);
        let entry = store.entries()[0].clone();
        assert_eq!(entry.id, "2-0");
        assert_eq!((entry.thumb.clone(), entry.still.clone()), (None, None));
        assert_eq!(store.prune(100 * HOUR, 1), 1);
        assert_eq!(store.clear(), 0);
        assert_eq!(std::fs::read(&victim).unwrap(), b"keep me");
        assert!(!plain("a/b") && !plain("..") && !plain("") && !plain(INDEX));
        assert!(plain("12-0-thumb.png"));
    }

    #[test]
    fn a_broken_or_missing_index_is_an_empty_history() {
        let b = bench("broken");
        assert!(b.store.is_empty());
        std::fs::create_dir_all(b.store.dir()).unwrap();
        std::fs::write(b.store.dir().join(INDEX), b"{ not json").unwrap();
        assert!(Store::open(b.store.dir().to_owned()).is_empty());
        std::fs::write(
            b.store.dir().join(INDEX),
            br#"{"version":1,"entries":[{"id":"9-0","kind":"gif","at":9,"file":"/p/a.gif","later":true}]}"#,
        )
        .unwrap();
        let store = Store::open(b.store.dir().to_owned());
        assert_eq!(store.entries()[0].kind, Kind::Gif);
        assert_eq!(store.entries()[0].millis, 0);
    }

    #[test]
    fn filters_sort_the_kinds() {
        for kind in Kind::ALL {
            assert!(Filter::All.admits(kind));
            let homes = Filter::ALL[1..].iter().filter(|f| f.admits(kind)).count();
            assert_eq!(homes, 1, "{kind:?}");
        }
        assert!(Filter::Screenshots.admits(Kind::Scroll));
        assert!(Filter::Screenshots.admits(Kind::Copy));
        assert!(!Filter::Videos.admits(Kind::Gif));
        for (i, filter) in Filter::ALL.into_iter().enumerate() {
            assert_eq!(filter.index(), i);
        }
        assert_eq!(Kind::Photo.badge(), None);
        assert_eq!(Kind::Gif.badge(), Some("gif"));
        assert!(Kind::Video.timed() && !Kind::Scroll.timed());
    }

    #[test]
    fn extensions_are_kept_when_they_are_plain() {
        assert_eq!(extension(Path::new("/a/b.PNG"), "png"), "png");
        assert_eq!(extension(Path::new("/a/b.webp"), "png"), "webp");
        assert_eq!(extension(Path::new("/a/b"), "png"), "png");
        assert_eq!(extension(Path::new("/a/b.we/rd"), "png"), "png");
        assert_eq!(extension(Path::new("/a/b.toolong"), "png"), "png");
    }
}
