use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::history::time::{Age, Kept};
use crate::shot::Kind;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Word {
    Area,
    Window,
    Screen,
    Photo,
    Scroll,
    Video,
    Gif,
    Text,
    Qr,
}

impl Word {
    pub const ALL: [Word; 9] = [
        Word::Area,
        Word::Window,
        Word::Screen,
        Word::Photo,
        Word::Scroll,
        Word::Video,
        Word::Gif,
        Word::Text,
        Word::Qr,
    ];

    pub fn find(word: &str) -> Option<Word> {
        let word = word.trim();
        Word::ALL
            .into_iter()
            .find(|w| [&EN, &TR].iter().any(|t| t.word(*w) == word))
    }
}

pub struct Menu {
    pub copy: &'static str,
    pub save_as: &'static str,
    pub open: &'static str,
    pub folder: &'static str,
    pub opacity: &'static str,
    pub through: &'static str,
    pub close: &'static str,
    pub close_all: &'static str,
}

pub struct Mac {
    pub menu_open: &'static str,
    pub menu_screen: &'static str,
    pub menu_screen_all: &'static str,
    pub menu_scroll: &'static str,
    pub menu_record: &'static str,
    pub menu_gif: &'static str,
    pub menu_text: &'static str,
    pub menu_qr: &'static str,
    pub menu_config: &'static str,
    pub menu_log: &'static str,
    pub menu_login: &'static str,
    pub menu_permissions: &'static str,
    pub menu_quit: &'static str,
    pub shot_hint: &'static str,
    pub key_taken: fn(&str) -> String,
    pub perm_title: &'static str,
    pub perm_body: &'static str,
    pub perm_restart: &'static str,
    pub perm_open: &'static str,
    pub perm_retry: &'static str,
    pub perm_quit: &'static str,
    pub menu_shortcuts: &'static str,
    pub keys_mac_title: &'static str,
    pub keys_mac_body: &'static str,
    pub keys_free_title: &'static str,
    pub keys_free_body: &'static str,
    pub keys_taken_title: &'static str,
    pub keys_taken_body: &'static str,
    pub keys_open: &'static str,
    pub keys_waiting: &'static str,
    pub keys_assign: &'static str,
    pub keys_later: &'static str,
    pub keys_done: &'static str,
    pub keys_rows: [&'static str; 3],
    pub keys_owners: [&'static str; 3],
    pub keys_failed: &'static str,
    pub keys_mac_again: fn(&str) -> String,
    pub menu_history: &'static str,
    pub hist_title: &'static str,
    pub hist_filters: [&'static str; 4],
    pub hist_filters_column: [&'static str; 4],
    pub hist_restore: &'static str,
    pub hist_remove: &'static str,
    pub hist_clear: &'static str,
    pub hist_more: &'static str,
    pub hist_empty: &'static str,
    pub hist_empty_body: fn(Kept) -> String,
    pub hist_none: &'static str,
    pub hist_gone: &'static str,
    pub hist_off: &'static str,
    pub hist_restored: &'static str,
    pub hist_failed: &'static str,
    pub hist_hint: &'static str,
    pub hist_hint_column: &'static str,
    pub hist_resize: &'static str,
    pub hist_resize_hint: &'static str,
    pub hist_resize_hint_column: &'static str,
    pub hist_reset: &'static str,
    pub hist_done: &'static str,
    pub hist_ago: fn(Age) -> String,
    pub hist_count: fn(usize, Kept) -> String,
}

pub struct Strings {
    pub lang: &'static str,
    pub app: &'static str,
    pub app_rec: &'static str,
    pub modes: [&'static str; 3],
    pub kinds: [(Kind, &'static str); 6],
    pub tips: &'static [(&'static str, &'static str)],
    pub colours: [&'static str; 7],
    pub pick_colour: &'static str,
    pub copy_only: &'static str,
    pub save_copy: &'static str,
    pub ocr_off: &'static str,
    pub qr_off: &'static str,
    pub video_off: &'static str,
    pub gif_off: &'static str,
    pub text_failed: &'static str,
    pub qr_failed: &'static str,
    pub no_text: &'static str,
    pub no_qr: &'static str,
    pub qr_code: &'static str,
    pub lines: fn(usize, usize) -> String,
    pub seconds: fn(u32) -> String,
    pub audio_on: &'static str,
    pub audio_off: &'static str,
    pub mic_on: &'static str,
    pub mic_off: &'static str,
    pub mic_live: &'static str,
    pub mic_idle: &'static str,
    pub mic_no_track: &'static str,
    pub mic_fixed: &'static str,
    pub mic_gone: &'static str,
    pub read_text: &'static str,
    pub read_qr: &'static str,
    pub scan_hint: fn(&str) -> String,
    pub rec_hint: fn(bool) -> String,
    pub window_key: &'static str,
    pub shot_hint: &'static str,
    pub scroll_hint: &'static str,
    pub scroll_down: &'static str,
    pub scroll_up: &'static str,
    pub scroll_lost: &'static str,
    pub scroll_saving: &'static str,
    pub scroll_height: fn(u32) -> String,
    pub scroll_failed: &'static str,
    pub text_none: &'static str,
    pub recognising: &'static str,
    pub picked: fn(usize, usize) -> String,
    pub copy: &'static str,
    pub copy_all: &'static str,
    pub ocr_hint: &'static str,
    pub text_copied: &'static str,
    pub qr_none: &'static str,
    pub qr_copied: &'static str,
    pub gif_saved: &'static str,
    pub video_saved: &'static str,
    pub photo_saved: &'static str,
    pub photo_copied: &'static str,
    pub pick_hint: &'static str,
    pub edit_failed: &'static str,
    pub rec_failed: &'static str,
    pub rec_no_audio: &'static str,
    pub rec_no_mic: &'static str,
    pub menu: Menu,
    pub save: &'static str,
    pub cancel: &'static str,
    pub save_failed: &'static str,
    pub pin_failed: &'static str,
    pub copied: &'static str,
    pub failed: &'static str,
    pub log_hint: &'static str,
    pub pictures_dir: &'static str,
    pub videos_dir: &'static str,
    pub rec_stop: &'static str,
    pub rec_saving: &'static str,
    pub config_invalid: &'static str,
    pub missing: fn(&str) -> String,
    pub mac: Mac,
}

impl Strings {
    pub fn tip(&self, name: &str) -> &'static str {
        self.tips
            .iter()
            .find(|(k, _)| *k == name)
            .map_or("", |(_, v)| v)
    }

    pub fn kind(&self, kind: Kind) -> &'static str {
        self.kinds
            .iter()
            .find(|(k, _)| *k == kind)
            .map_or("", |(_, v)| v)
    }

    pub fn word(&self, word: Word) -> &'static str {
        match word {
            Word::Area => self.modes[0],
            Word::Window => self.modes[1],
            Word::Screen => self.modes[2],
            Word::Photo => self.kind(Kind::Photo),
            Word::Scroll => self.kind(Kind::Scroll),
            Word::Video => self.kind(Kind::Video),
            Word::Gif => self.kind(Kind::Gif),
            Word::Text => self.kind(Kind::Text),
            Word::Qr => self.kind(Kind::Qr),
        }
    }

    pub fn kind_off(&self, kind: Kind) -> &'static str {
        match kind {
            Kind::Photo | Kind::Scroll => "",
            Kind::Video => self.video_off,
            Kind::Gif => self.gif_off,
            Kind::Text => self.ocr_off,
            Kind::Qr => self.qr_off,
        }
    }

    pub fn kind_tip(&self, kind: Kind) -> &'static str {
        self.tip(match kind {
            Kind::Photo => "photo",
            Kind::Scroll => "scroll",
            Kind::Video => "record",
            Kind::Gif => "gif",
            Kind::Text => "ocr",
            Kind::Qr => "qr",
        })
    }
}

pub fn lang_from(locale: &str) -> &'static str {
    if locale.starts_with("tr") { "tr" } else { "en" }
}

fn env_locale(keys: &[&str]) -> String {
    keys.iter()
        .filter_map(|k| std::env::var(k).ok())
        .find(|v| names_language(v))
        .unwrap_or_default()
}

fn locale() -> String {
    env_locale(&["LC_ALL", "LC_MESSAGES", "LANG"])
}

pub fn for_lang(lang: &str) -> &'static Strings {
    if lang == "tr" { &TR } else { &EN }
}

static CURRENT: OnceLock<&'static Strings> = OnceLock::new();

fn names_language(locale: &str) -> bool {
    let name = locale.split(['.', '@']).next().unwrap_or_default();
    !name.is_empty() && name != "C" && name != "POSIX"
}

// LaunchServices and Terminal set LANG from the region, not the interface language.
fn chosen<'a>(explicit: &'a str, system: &'a str, lang: &'a str) -> &'a str {
    [explicit, system, lang]
        .into_iter()
        .find(|l| names_language(l))
        .unwrap_or_default()
}

pub fn init(system: &str) {
    let explicit = env_locale(&["LC_ALL", "LC_MESSAGES"]);
    let lang = env_locale(&["LANG"]);
    let _ = CURRENT.set(for_lang(lang_from(chosen(&explicit, system, &lang))));
}

pub fn t() -> &'static Strings {
    CURRENT.get_or_init(|| for_lang(lang_from(&locale())))
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

// ---- english

pub static EN: Strings = Strings {
    lang: "en",
    app: "Screenshot",
    app_rec: "Screen recording",
    modes: ["area", "window", "screen"],
    kinds: [
        (Kind::Photo, "photo"),
        (Kind::Scroll, "scroll"),
        (Kind::Video, "video"),
        (Kind::Gif, "gif"),
        (Kind::Text, "text"),
        (Kind::Qr, "qr"),
    ],
    tips: &[
        ("select", "Select"),
        ("pen", "Pen"),
        ("highlighter", "Highlighter"),
        ("line", "Line"),
        ("arrow", "Arrow"),
        ("rect", "Rectangle"),
        ("ellipse", "Ellipse"),
        ("step", "Numbered step"),
        ("text", "Text"),
        ("blur", "Pixelate (not safe for secrets, use Redact)"),
        ("redact", "Redact (solid box)"),
        ("undo", "Undo"),
        ("redo", "Redo"),
        ("copy", "Copy"),
        ("save", "Save"),
        ("pin", "Pin to screen"),
        ("ocr", "Recognise text"),
        ("close", "Cancel"),
        ("check", "Done"),
        ("folder", "Show in folder"),
        ("open", "Open"),
        ("trash", "Delete"),
        ("record", "Record"),
        ("gif", "GIF"),
        ("scroll", "Scrolling capture"),
        ("timer", "Delay"),
        ("window", "Window"),
        ("region", "Region"),
        ("screen", "Screen"),
        ("colour", "Colour"),
        ("size", "Size"),
        ("thinner", "Smaller"),
        ("thicker", "Larger"),
        ("light", "Light"),
        ("dark", "Dark"),
        ("photo", "Screenshot"),
        ("qr", "Read QR code"),
        ("back", "Back to editing"),
        ("dismiss", "Dismiss"),
    ],
    colours: ["Red", "Amber", "Green", "Blue", "Violet", "White", "Black"],
    pick_colour: "Pick colour from screen",
    copy_only: "Copy only",
    save_copy: "Save and copy",
    ocr_off: "Text recognition is turned off",
    qr_off: "QR reading is turned off",
    video_off: "Video recording is turned off",
    gif_off: "GIF recording is turned off",
    text_failed: "Could not read text",
    qr_failed: "Could not read the QR code",
    no_text: "No text",
    no_qr: "No QR code",
    qr_code: "QR code",
    lines: |n, c| {
        format!(
            "{} · {}",
            plural(n, "line", "lines"),
            plural(c, "character", "characters")
        )
    },
    seconds: |n| format!("{n} s"),
    audio_on: "Audio on",
    audio_off: "Audio off",
    mic_on: "Microphone on",
    mic_off: "Microphone off",
    mic_live: "Microphone on · click to turn it off",
    mic_idle: "Microphone off · click to turn it on",
    mic_no_track: "The microphone can't be added to this recording; turn it on before you start",
    mic_fixed: "The microphone can't be switched in this recording",
    mic_gone: "The microphone was lost",
    read_text: "read text",
    read_qr: "read QR",
    scan_hint: |a| {
        format!("drag  area     space  window     tab  mode     r  kind     ↵  {a}     esc  cancel")
    },
    rec_hint: |audio| {
        format!(
            "drag  area     space  window     r  kind     t  delay{}     ↵  start recording     esc  cancel",
            if audio {
                "     a  audio     m  mic"
            } else {
                ""
            }
        )
    },
    window_key: "space  window",
    shot_hint: "drag  area     space  window     tab  mode     r  kind     t  delay     ↵  capture     esc  cancel",
    scroll_hint: "drag  area     space  window     tab  mode     r  kind     ↵  start scrolling     esc  cancel",
    scroll_down: "Scroll down…",
    scroll_up: "Scrolled up · keep going down",
    scroll_lost: "Lost track · scroll slower",
    scroll_saving: "Stitching…",
    scroll_height: |n| format!("{n} px tall"),
    scroll_failed: "Could not stitch the long screenshot",
    text_none: "No readable text found in this area",
    recognising: "Recognising…",
    picked: |n, c| {
        format!(
            "{} · {} selected",
            plural(n, "line", "lines"),
            plural(c, "character", "characters")
        )
    },
    copy: "Copy",
    copy_all: "Copy all",
    ocr_hint: "drag  select     double-click  word     triple-click  line     ctrl+a  all     ctrl+c  copy     esc  close",
    text_copied: "Text copied to clipboard",
    qr_none: "No readable QR code found in this area",
    qr_copied: "QR code copied to clipboard · content hidden for safety",
    gif_saved: "GIF saved and copied · click to open",
    video_saved: "Video saved, file copied · click to open",
    photo_saved: "Saved and copied · click to open",
    photo_copied: "Copied to clipboard · click to open",
    pick_hint: "click  pick colour     esc  back",
    edit_failed: "Could not save the edit",
    rec_failed: "Could not save the recording",
    rec_no_audio: "Recorded without audio",
    rec_no_mic: "Recorded without the microphone",
    menu: Menu {
        copy: "Copy",
        save_as: "Save as…",
        open: "Open",
        folder: "Show in folder",
        opacity: "Opacity",
        through: "Click-through",
        close: "Close",
        close_all: "Close all pins",
    },
    save: "Save",
    cancel: "Cancel",
    save_failed: "Could not save the file",
    pin_failed: "Could not pin this image",
    copied: "Copied",
    failed: "Could not take the screenshot",
    log_hint: "Details: screepy log",
    pictures_dir: "Screenshots",
    videos_dir: "Screen Recordings",
    rec_stop: "Stop recording",
    rec_saving: "Saving…",
    config_invalid: "Settings file has errors · keeping the previous settings",
    missing: |tool| format!("{tool} is not installed"),
    mac: Mac {
        menu_open: "Capture Area or Window",
        menu_screen: "Capture Screen",
        menu_screen_all: "Capture All Screens",
        menu_scroll: "Scrolling Capture",
        menu_record: "Record Video",
        menu_gif: "Record GIF",
        menu_text: "Read Text",
        menu_qr: "Read QR Code",
        menu_config: "Open Settings File",
        menu_log: "Open Log",
        menu_login: "Start at Login",
        menu_permissions: "Screen Recording Permission…",
        menu_quit: "Quit Screepy",
        shot_hint: "drag  area     space  window     tab  mode     t  delay     ↵  capture     esc  cancel",
        key_taken: |key| format!("The shortcut {key} is taken by another application"),
        perm_title: "Screepy needs the Screen Recording permission",
        perm_body: "macOS only lets Screepy see the screen after you allow it in System Settings, under Privacy & Security, Screen & System Audio Recording.",
        perm_restart: "After turning it on, quit Screepy and open it again.",
        perm_open: "Open System Settings",
        perm_retry: "Check Again",
        perm_quit: "Quit Screepy",
        menu_shortcuts: "Keyboard Shortcuts…",
        keys_mac_title: "macOS uses its screenshot shortcuts",
        keys_mac_body: "macOS answers ⌘⇧3, ⌘⇧4 and ⌘⇧5 itself. Turn them off in Keyboard settings, under Keyboard Shortcuts… > Screenshots; Screepy sees the change while this window is open.",
        keys_free_title: "macOS screenshot shortcuts are off",
        keys_free_body: "These shortcuts are free. Give them to Screepy? They replace the open, screen and record shortcuts in the settings file.",
        keys_taken_title: "The shortcuts are Screepy's",
        keys_taken_body: "The [keys] section of the settings file is updated. If macOS takes one back, Screepy tells you.",
        keys_open: "Open Keyboard Settings",
        keys_waiting: "Waiting for the change",
        keys_assign: "Give Them to Screepy",
        keys_later: "Not Now",
        keys_done: "Done",
        keys_rows: [
            "Screen under the pointer",
            "Area or window",
            "Video recording",
        ],
        keys_owners: ["macOS", "Free", "Screepy"],
        keys_failed: "Cannot update the settings file",
        keys_mac_again: |key| {
            format!(
                "macOS answers {key} again. Turn it off in Keyboard settings, under Keyboard Shortcuts… > Screenshots."
            )
        },
        menu_history: "Capture History",
        hist_title: "History",
        hist_filters: ["All", "Screenshots", "Videos", "GIFs"],
        hist_filters_column: ["All", "Screens", "Videos", "GIFs"],
        hist_restore: "Restore",
        hist_remove: "Remove from History",
        hist_clear: "Clear History",
        hist_more: "More",
        hist_empty: "No captures yet",
        hist_empty_body: |kept| {
            format!(
                "Screenshots, recordings and GIFs you take show up here and stay for {}.",
                kept_en(kept)
            )
        },
        hist_none: "Nothing of this kind in the history",
        hist_gone: "File moved or deleted",
        hist_off: "The capture history is turned off",
        hist_restored: "From the history · click to open",
        hist_failed: "Could not bring the capture back",
        hist_hint: "←→  move     ↩  restore     ⌫  remove     ⌘1–4  filter     esc  close",
        hist_hint_column: "↑↓  move   ↩  restore   esc  close",
        hist_resize: "Resize Panel",
        hist_resize_hint: "Drag an edge to resize     ↩  done",
        hist_resize_hint_column: "Drag an edge     ↩  done",
        hist_reset: "Reset",
        hist_done: "Done",
        hist_ago: |age| match age {
            Age::Now => "just now".to_owned(),
            Age::Seconds(n) => format!("{} ago", plural(n as usize, "second", "seconds")),
            Age::Minutes(n) => format!("{} ago", plural(n as usize, "minute", "minutes")),
            Age::Hours(n) => format!("{} ago", plural(n as usize, "hour", "hours")),
            Age::Days(n) => format!("{} ago", plural(n as usize, "day", "days")),
        },
        hist_count: |n, kept| {
            format!(
                "{} · kept for {}",
                plural(n, "capture", "captures"),
                kept_en(kept)
            )
        },
    },
};

fn kept_en(kept: Kept) -> String {
    match kept {
        Kept::Hours(n) => plural(n as usize, "hour", "hours"),
        Kept::Days(n) => plural(n as usize, "day", "days"),
    }
}

fn kept_tr(kept: Kept) -> String {
    match kept {
        Kept::Hours(n) => format!("{n} saat"),
        Kept::Days(n) => format!("{n} gün"),
    }
}

// ---- turkish

pub static TR: Strings = Strings {
    lang: "tr",
    app: "Ekran görüntüsü",
    app_rec: "Ekran kaydı",
    modes: ["alan", "pencere", "ekran"],
    kinds: [
        (Kind::Photo, "foto"),
        (Kind::Scroll, "uzun"),
        (Kind::Video, "video"),
        (Kind::Gif, "gif"),
        (Kind::Text, "yazı"),
        (Kind::Qr, "qr"),
    ],
    tips: &[
        ("select", "Seç"),
        ("pen", "Kalem"),
        ("highlighter", "Vurgulayıcı"),
        ("line", "Çizgi"),
        ("arrow", "Ok"),
        ("rect", "Dikdörtgen"),
        ("ellipse", "Elips"),
        ("step", "Numaralı adım"),
        ("text", "Yazı"),
        (
            "blur",
            "Pikselleştir (gizli bilgi için güvenli değil, Karart'ı kullan)",
        ),
        ("redact", "Karart (dolu kutu)"),
        ("undo", "Geri al"),
        ("redo", "Yinele"),
        ("copy", "Kopyala"),
        ("save", "Kaydet"),
        ("pin", "Ekrana sabitle"),
        ("ocr", "Yazıyı tanı"),
        ("close", "Vazgeç"),
        ("check", "Bitti"),
        ("folder", "Klasörde göster"),
        ("open", "Aç"),
        ("trash", "Sil"),
        ("record", "Kayıt"),
        ("gif", "GIF"),
        ("scroll", "Kaydırmalı çekim"),
        ("timer", "Gecikme"),
        ("window", "Pencere"),
        ("region", "Alan"),
        ("screen", "Ekran"),
        ("colour", "Renk"),
        ("size", "Kalınlık"),
        ("thinner", "İncelt"),
        ("thicker", "Kalınlaştır"),
        ("light", "Açık"),
        ("dark", "Koyu"),
        ("photo", "Ekran görüntüsü"),
        ("qr", "QR kodu oku"),
        ("back", "Düzenlemeye dön"),
        ("dismiss", "Kapat"),
    ],
    colours: [
        "Kırmızı",
        "Kehribar",
        "Yeşil",
        "Mavi",
        "Mor",
        "Beyaz",
        "Siyah",
    ],
    pick_colour: "Ekrandan renk al",
    copy_only: "Yalnızca kopyala",
    save_copy: "Kaydet ve kopyala",
    ocr_off: "Yazı okuma kapalı",
    qr_off: "QR okuma kapalı",
    video_off: "Video kaydı kapalı",
    gif_off: "GIF kaydı kapalı",
    text_failed: "Yazı okunamadı",
    qr_failed: "QR kod okunamadı",
    no_text: "Yazı yok",
    no_qr: "QR kod yok",
    qr_code: "QR kod",
    lines: |n, c| format!("{n} satır · {c} karakter"),
    seconds: |n| format!("{n} sn"),
    audio_on: "Ses açık",
    audio_off: "Ses kapalı",
    mic_on: "Mikrofon açık",
    mic_off: "Mikrofon kapalı",
    mic_live: "Mikrofon açık · kapatmak için tıkla",
    mic_idle: "Mikrofon kapalı · açmak için tıkla",
    mic_no_track: "Mikrofon bu kayda eklenemez; kayda başlamadan önce aç",
    mic_fixed: "Mikrofon bu kayıtta açılıp kapatılamaz",
    mic_gone: "Mikrofon bağlantısı koptu",
    read_text: "yazıyı oku",
    read_qr: "QR oku",
    scan_hint: |a| {
        format!(
            "sürükle  alan     boşluk  pencere     tab  kip     r  tür     ↵  {a}     esc  iptal"
        )
    },
    rec_hint: |audio| {
        format!(
            "sürükle  alan     boşluk  pencere     r  tür     t  gecikme{}     ↵  kaydı başlat     esc  iptal",
            if audio {
                "     a  ses     m  mikrofon"
            } else {
                ""
            }
        )
    },
    window_key: "boşluk  pencere",
    shot_hint: "sürükle  alan     boşluk  pencere     tab  kip     r  tür     t  gecikme     ↵  çek     esc  iptal",
    scroll_hint: "sürükle  alan     boşluk  pencere     tab  kip     r  tür     ↵  kaydırmaya başla     esc  iptal",
    scroll_down: "Aşağı kaydır…",
    scroll_up: "Yukarı kaydırıldı · aşağı devam et",
    scroll_lost: "İz kaybedildi · daha yavaş kaydır",
    scroll_saving: "Birleştiriliyor…",
    scroll_height: |n| format!("{n} px uzunluk"),
    scroll_failed: "Uzun ekran görüntüsü birleştirilemedi",
    text_none: "Bu alanda okunabilir bir yazı bulunamadı",
    recognising: "Okunuyor…",
    picked: |n, c| format!("{n} satır · {c} karakter seçili"),
    copy: "Kopyala",
    copy_all: "Tümünü kopyala",
    ocr_hint: "sürükle  seç     çift tık  kelime     üç tık  satır     ctrl+a  tümü     ctrl+c  kopyala     esc  kapat",
    text_copied: "Yazı panoya kopyalandı",
    qr_none: "Bu alanda okunabilir bir QR kod bulunamadı",
    qr_copied: "QR kod panoya kopyalandı · içerik güvenlik için gösterilmiyor",
    gif_saved: "GIF kaydedildi ve kopyalandı · açmak için tıkla",
    video_saved: "Video kaydedildi, dosya kopyalandı · açmak için tıkla",
    photo_saved: "Kaydedildi ve kopyalandı · açmak için tıkla",
    photo_copied: "Panoya kopyalandı · açmak için tıkla",
    pick_hint: "tıkla  renk al     esc  geri",
    edit_failed: "Düzenleme kaydedilemedi",
    rec_failed: "Kayıt kaydedilemedi",
    rec_no_audio: "Ses olmadan kaydedildi",
    rec_no_mic: "Mikrofon olmadan kaydedildi",
    menu: Menu {
        copy: "Kopyala",
        save_as: "Farklı kaydet…",
        open: "Aç",
        folder: "Klasörde göster",
        opacity: "Saydamlık",
        through: "Tıklamayı geçir",
        close: "Kapat",
        close_all: "Tüm sabitlenenleri kapat",
    },
    save: "Kaydet",
    cancel: "Vazgeç",
    save_failed: "Dosya kaydedilemedi",
    pin_failed: "Bu görüntü sabitlenemedi",
    copied: "Kopyalandı",
    failed: "Ekran görüntüsü alınamadı",
    log_hint: "Ayrıntılar: screepy log",
    pictures_dir: "Ekran Görüntüleri",
    videos_dir: "Ekran Kayıtları",
    rec_stop: "Kaydı durdur",
    rec_saving: "Kaydediliyor…",
    config_invalid: "Ayar dosyasında hata var · önceki ayarlar korunuyor",
    missing: |tool| format!("{tool} yüklü değil"),
    mac: Mac {
        menu_open: "Alan veya Pencere Yakala",
        menu_screen: "Ekranı Yakala",
        menu_screen_all: "Tüm Ekranları Yakala",
        menu_scroll: "Kaydırmalı Yakalama",
        menu_record: "Video Kaydet",
        menu_gif: "GIF Kaydet",
        menu_text: "Metin Oku",
        menu_qr: "QR Kodu Oku",
        menu_config: "Ayar Dosyasını Aç",
        menu_log: "Günlüğü Aç",
        menu_login: "Girişte Başlat",
        menu_permissions: "Ekran Kaydı İzni…",
        menu_quit: "Screepy'den Çık",
        shot_hint: "sürükle  alan     boşluk  pencere     tab  kip     t  gecikme     ↵  çek     esc  iptal",
        key_taken: |key| format!("{key} kısayolunu başka bir uygulama kullanıyor"),
        perm_title: "Screepy için Ekran Kaydı izni gerekiyor",
        perm_body: "macOS, Sistem Ayarları'nda Gizlilik ve Güvenlik, Ekran ve Sistem Sesi Kaydı altında izin verene kadar Screepy'nin ekranı görmesine izin vermez.",
        perm_restart: "İzni açtıktan sonra Screepy'den çıkıp yeniden aç.",
        perm_open: "Sistem Ayarları'nı Aç",
        perm_retry: "Yeniden Denetle",
        perm_quit: "Screepy'den Çık",
        menu_shortcuts: "Klavye Kısayolları…",
        keys_mac_title: "macOS ekran görüntüsü kısayollarını kullanıyor",
        keys_mac_body: "⌘⇧3, ⌘⇧4 ve ⌘⇧5'e macOS kendisi cevap veriyor. Bunları Klavye ayarlarında, Klavye Kestirmeleri… > Ekran Resimleri altında kapat; bu pencere açıkken Screepy değişikliği kendisi görür.",
        keys_free_title: "macOS kısayolları kapalı",
        keys_free_body: "Bu kısayollar boşta. Screepy'ye atansın mı? Ayar dosyasındaki open, screen ve record kısayollarının yerini alırlar.",
        keys_taken_title: "Kısayollar Screepy'de",
        keys_taken_body: "Ayar dosyasındaki [keys] bölümü güncellendi. macOS birini geri alırsa Screepy haber verir.",
        keys_open: "Klavye Ayarlarını Aç",
        keys_waiting: "Değişiklik bekleniyor",
        keys_assign: "Screepy'ye Ata",
        keys_later: "Şimdi Değil",
        keys_done: "Tamam",
        keys_rows: ["İmlecin olduğu ekran", "Alan veya pencere", "Video kaydı"],
        keys_owners: ["macOS", "Boşta", "Screepy"],
        keys_failed: "Ayar dosyası güncellenemedi",
        keys_mac_again: |key| {
            format!(
                "{key} kısayoluna yine macOS cevap veriyor. Klavye ayarlarında, Klavye Kestirmeleri… > Ekran Resimleri altında kapat."
            )
        },
        menu_history: "Yakalama Geçmişi",
        hist_title: "Geçmiş",
        hist_filters: ["Tümü", "Ekran görüntüleri", "Videolar", "GIF'ler"],
        hist_filters_column: ["Tümü", "Görüntüler", "Videolar", "GIF'ler"],
        hist_restore: "Geri Getir",
        hist_remove: "Geçmişten Kaldır",
        hist_clear: "Geçmişi Temizle",
        hist_more: "Diğer",
        hist_empty: "Henüz yakalama yok",
        hist_empty_body: |kept| {
            format!(
                "Aldığın ekran görüntüleri, kayıtlar ve GIF'ler burada görünür ve {} saklanır.",
                kept_tr(kept)
            )
        },
        hist_none: "Geçmişte bu türden bir yakalama yok",
        hist_gone: "Dosya taşınmış ya da silinmiş",
        hist_off: "Yakalama geçmişi kapalı",
        hist_restored: "Geçmişten · açmak için tıkla",
        hist_failed: "Yakalama geri getirilemedi",
        hist_hint: "←→  gezin     ↩  geri getir     ⌫  kaldır     ⌘1–4  süzgeç     esc  kapat",
        hist_hint_column: "↑↓  gezin   ↩  geri getir   esc  kapat",
        hist_resize: "Paneli Boyutlandır",
        hist_resize_hint: "Boyutlandırmak için bir kenarı sürükle     ↩  bitti",
        hist_resize_hint_column: "Kenarı sürükle     ↩  bitti",
        hist_reset: "Sıfırla",
        hist_done: "Bitti",
        hist_ago: |age| match age {
            Age::Now => "az önce".to_owned(),
            Age::Seconds(n) => format!("{n} saniye önce"),
            Age::Minutes(n) => format!("{n} dakika önce"),
            Age::Hours(n) => format!("{n} saat önce"),
            Age::Days(n) => format!("{n} gün önce"),
        },
        hist_count: |n, kept| format!("{n} yakalama · {} saklanır", kept_tr(kept)),
    },
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_language_from_locale() {
        assert_eq!(lang_from("tr_TR.UTF-8"), "tr");
        assert_eq!(lang_from("en_US.UTF-8"), "en");
        assert_eq!(lang_from(""), "en");
    }

    #[test]
    fn c_and_posix_locales_defer_to_the_system() {
        assert_eq!(chosen("C.UTF-8", "tr-TR", ""), "tr-TR");
        assert_eq!(chosen("C", "tr-TR", ""), "tr-TR");
        assert_eq!(chosen("POSIX", "tr-TR", ""), "tr-TR");
        assert_eq!(chosen("", "tr-TR", ""), "tr-TR");
        assert_eq!(chosen("C.UTF-8", "", "C"), "");
        assert!(!names_language("C@euro"));
        assert!(names_language("tr_TR.UTF-8"));
    }

    #[test]
    fn system_language_outranks_lang_but_not_lc_variables() {
        assert_eq!(chosen("", "en-US", "tr_TR.UTF-8"), "en-US");
        assert_eq!(lang_from(chosen("", "en-TR", "tr_TR.UTF-8")), "en");
        assert_eq!(chosen("en_US.UTF-8", "tr-TR", "tr_TR.UTF-8"), "en_US.UTF-8");
        assert_eq!(chosen("", "", "tr_TR.UTF-8"), "tr_TR.UTF-8");
    }

    #[test]
    fn tables_have_same_tips() {
        let en: Vec<_> = EN.tips.iter().map(|t| t.0).collect();
        let tr: Vec<_> = TR.tips.iter().map(|t| t.0).collect();
        assert_eq!(en, tr);
        assert_eq!(TR.tip("pin"), "Ekrana sabitle");
        assert_eq!(EN.tip("missing"), "");
    }

    fn entries(s: &Strings) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = Vec::new();
        macro_rules! text {
            ($($f:ident),* $(,)?) => { $( out.push((stringify!($f).into(), s.$f.to_owned())); )* };
        }
        text!(
            app,
            app_rec,
            pick_colour,
            copy_only,
            save_copy,
            ocr_off,
            qr_off,
            video_off,
            gif_off,
            text_failed,
            qr_failed,
            no_text,
            no_qr,
            qr_code,
            audio_on,
            audio_off,
            mic_on,
            mic_off,
            mic_live,
            mic_idle,
            mic_no_track,
            mic_fixed,
            mic_gone,
            read_text,
            read_qr,
            window_key,
            shot_hint,
            scroll_hint,
            scroll_down,
            scroll_up,
            scroll_lost,
            scroll_saving,
            scroll_failed,
            text_none,
            recognising,
            copy,
            copy_all,
            ocr_hint,
            text_copied,
            qr_none,
            qr_copied,
            gif_saved,
            video_saved,
            photo_saved,
            photo_copied,
            pick_hint,
            edit_failed,
            rec_failed,
            rec_no_audio,
            rec_no_mic,
            save,
            cancel,
            save_failed,
            pin_failed,
            copied,
            failed,
            pictures_dir,
            videos_dir,
            config_invalid,
            rec_stop,
            rec_saving,
        );
        let mac = &s.mac;
        for (k, v) in [
            ("menu_open", mac.menu_open),
            ("menu_screen", mac.menu_screen),
            ("menu_screen_all", mac.menu_screen_all),
            ("menu_config", mac.menu_config),
            ("menu_permissions", mac.menu_permissions),
            ("menu_quit", mac.menu_quit),
            ("shot_hint", mac.shot_hint),
            ("perm_title", mac.perm_title),
            ("perm_body", mac.perm_body),
            ("perm_restart", mac.perm_restart),
            ("perm_open", mac.perm_open),
            ("perm_retry", mac.perm_retry),
            ("perm_quit", mac.perm_quit),
            ("menu_shortcuts", mac.menu_shortcuts),
            ("keys_mac_title", mac.keys_mac_title),
            ("keys_mac_body", mac.keys_mac_body),
            ("keys_free_title", mac.keys_free_title),
            ("keys_free_body", mac.keys_free_body),
            ("keys_taken_title", mac.keys_taken_title),
            ("keys_taken_body", mac.keys_taken_body),
            ("keys_open", mac.keys_open),
            ("keys_waiting", mac.keys_waiting),
            ("keys_assign", mac.keys_assign),
            ("keys_later", mac.keys_later),
            ("keys_done", mac.keys_done),
            ("keys_failed", mac.keys_failed),
            ("menu_history", mac.menu_history),
            ("hist_title", mac.hist_title),
            ("hist_restore", mac.hist_restore),
            ("hist_remove", mac.hist_remove),
            ("hist_clear", mac.hist_clear),
            ("hist_more", mac.hist_more),
            ("hist_empty", mac.hist_empty),
            ("hist_none", mac.hist_none),
            ("hist_gone", mac.hist_gone),
            ("hist_off", mac.hist_off),
            ("hist_restored", mac.hist_restored),
            ("hist_failed", mac.hist_failed),
            ("hist_hint", mac.hist_hint),
            ("hist_hint_column", mac.hist_hint_column),
            ("hist_resize", mac.hist_resize),
            ("hist_resize_hint", mac.hist_resize_hint),
            ("hist_resize_hint_column", mac.hist_resize_hint_column),
            ("hist_reset", mac.hist_reset),
            ("hist_done", mac.hist_done),
        ] {
            out.push((format!("mac.{k}"), v.into()));
        }
        out.push(("mac.key_taken".into(), (mac.key_taken)("x")));
        out.push(("mac.keys_mac_again".into(), (mac.keys_mac_again)("x")));
        out.push((
            "mac.hist_empty_body".into(),
            (mac.hist_empty_body)(Kept::Hours(24)),
        ));
        out.push(("mac.hist_ago".into(), (mac.hist_ago)(Age::Minutes(3))));
        out.push(("mac.hist_count".into(), (mac.hist_count)(4, Kept::Days(2))));
        for (i, filter) in mac.hist_filters.iter().enumerate() {
            out.push((format!("mac.hist_filters.{i}"), (*filter).into()));
        }
        for (i, filter) in mac.hist_filters_column.iter().enumerate() {
            out.push((format!("mac.hist_filters_column.{i}"), (*filter).into()));
        }
        for (i, (row, owner)) in mac.keys_rows.iter().zip(mac.keys_owners).enumerate() {
            out.push((format!("mac.keys_rows.{i}"), (*row).into()));
            out.push((format!("mac.keys_owners.{i}"), owner.into()));
        }
        let m = &s.menu;
        for (k, v) in [
            ("copy", m.copy),
            ("save_as", m.save_as),
            ("open", m.open),
            ("folder", m.folder),
            ("opacity", m.opacity),
            ("through", m.through),
            ("close", m.close),
            ("close_all", m.close_all),
        ] {
            out.push((format!("menu.{k}"), v.into()));
        }
        for (i, v) in s.modes.iter().enumerate() {
            out.push((format!("modes.{i}"), (*v).into()));
        }
        for (i, v) in s.colours.iter().enumerate() {
            out.push((format!("colours.{i}"), (*v).into()));
        }
        for (k, v) in &s.kinds {
            out.push((format!("kinds.{k:?}"), (*v).into()));
        }
        for (k, v) in s.tips {
            out.push((format!("tips.{k}"), (*v).into()));
        }
        out.push(("lines".into(), (s.lines)(2, 3)));
        out.push(("seconds".into(), (s.seconds)(3)));
        out.push(("missing".into(), (s.missing)("x")));
        out.push(("scan_hint".into(), (s.scan_hint)("x")));
        out.push(("rec_hint".into(), (s.rec_hint)(true)));
        out.push(("scroll_height".into(), (s.scroll_height)(1200)));
        out.push(("picked".into(), (s.picked)(2, 3)));
        out
    }

    #[test]
    fn tables_have_identical_keys() {
        let en = entries(&EN);
        let tr = entries(&TR);
        let keys = |e: &[(String, String)]| e.iter().map(|(k, _)| k.clone()).collect::<Vec<_>>();
        assert_eq!(keys(&en), keys(&tr));
        let mut unique = keys(&en);
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), en.len(), "duplicate keys");
        for (k, v) in en.iter().chain(tr.iter()) {
            assert!(!v.trim().is_empty(), "empty string for {k}");
        }
        assert_eq!(EN.tips.len(), 39);
        assert_eq!((EN.lang, TR.lang), ("en", "tr"));
    }

    #[test]
    fn hints_keep_their_arguments() {
        for s in [&EN, &TR] {
            assert!((s.scan_hint)("@@").contains("@@"));
            assert!((s.scroll_height)(4321).contains("4321"));
            assert!((s.picked)(7, 9).contains('7') && (s.picked)(7, 9).contains('9'));
            assert!((s.rec_hint)(true).len() > (s.rec_hint)(false).len());
            assert_eq!(s.kind(Kind::Video), "video");
            assert!(!s.kind_tip(Kind::Text).is_empty());
        }
    }

    #[test]
    fn history_times_read_naturally() {
        let en = EN.mac.hist_ago;
        assert_eq!(en(Age::Now), "just now");
        assert_eq!(en(Age::Seconds(8)), "8 seconds ago");
        assert_eq!(en(Age::Minutes(1)), "1 minute ago");
        assert_eq!(en(Age::Hours(3)), "3 hours ago");
        assert_eq!(en(Age::Days(1)), "1 day ago");
        let tr = TR.mac.hist_ago;
        assert_eq!(tr(Age::Now), "az önce");
        assert_eq!(tr(Age::Seconds(8)), "8 saniye önce");
        assert_eq!(tr(Age::Minutes(1)), "1 dakika önce");
        assert_eq!(tr(Age::Hours(3)), "3 saat önce");
        assert_eq!(tr(Age::Days(2)), "2 gün önce");
        assert_eq!(
            (EN.mac.hist_count)(1, Kept::Hours(24)),
            "1 capture · kept for 24 hours"
        );
        assert_eq!(
            (EN.mac.hist_count)(12, Kept::Hours(1)),
            "12 captures · kept for 1 hour"
        );
        assert_eq!(
            (EN.mac.hist_count)(2, Kept::Days(3)),
            "2 captures · kept for 3 days"
        );
        assert_eq!(
            (TR.mac.hist_count)(12, Kept::Days(3)),
            "12 yakalama · 3 gün saklanır"
        );
        assert!((EN.mac.hist_empty_body)(Kept::Hours(24)).ends_with("stay for 24 hours."));
        assert!((TR.mac.hist_empty_body)(Kept::Hours(24)).ends_with("24 saat saklanır."));
        for s in [&EN, &TR] {
            for part in ["←→", "↩", "⌫", "⌘1–4", "esc"] {
                assert!(s.mac.hist_hint.contains(part), "{part}");
            }
            for label in s.mac.hist_filters_column {
                assert!(label.chars().count() <= 10, "{label}");
            }
            assert!(s.mac.hist_resize_hint_column.chars().count() <= 28);
            assert!(s.mac.hist_resize_hint_column.contains('↩'));
            assert!(s.mac.hist_hint_column.chars().count() <= 40);
        }
    }

    #[test]
    fn plurals() {
        assert_eq!((EN.lines)(1, 5), "1 line · 5 characters");
        assert_eq!((EN.lines)(2, 1), "2 lines · 1 character");
        assert_eq!((TR.seconds)(3), "3 sn");
        assert_eq!((TR.missing)("tesseract"), "tesseract yüklü değil");
        assert!((EN.rec_hint)(true).contains("a  audio     m  mic"));
        assert!(!(EN.rec_hint)(false).contains("mic"));
    }
}
