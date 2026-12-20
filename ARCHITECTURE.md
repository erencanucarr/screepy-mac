# screepy-mac architecture

screepy-mac is the macOS port of [screepy](https://github.com/erencanucarr/screepy). It
keeps the Linux design: one Rust binary, `screepy daemon` owns every on-screen surface and
every capture, the other subcommands are thin clients that send one JSON line to the
daemon's Unix socket. On macOS the daemon lives in `Screepy.app` and adds a menu bar item
and global shortcuts.

State: version 0.1.1, every phase of the port run on a Mac (macOS 26, Apple Silicon). The
pure parts and the views are tested on Linux as well; `DECISIONS.md` lists what is decided,
assumed and open.

## Build and run

On Linux (NixOS). The default shell has Rust 1.99 and rustfmt; GPUI needs 1.100, which the
`cross` shell has:

```sh
nix develop -c cargo fmt --all --check
nix develop -c cargo test --workspace --no-default-features      # core + pure platform tests
nix develop -c cargo clippy --workspace --no-default-features --all-targets -- -D warnings
nix develop .#cross -c cargo clippy -p screepy-mac --all-targets --features test-support -- -D warnings
nix develop .#cross -c cargo test -p screepy-mac --features test-support   # + headless GPUI tests
nix develop .#cross -c cargo clippy -p screepy-mac --no-default-features --all-targets \
    --target aarch64-apple-darwin -- -D warnings                 # the objc2 layer, for macOS
```

On macOS (rustup reads `rust-toolchain.toml`, Xcode provides the Metal compiler GPUI needs):

```sh
cargo test --workspace
tools/bundle.sh && tools/sign.sh                        # dist/Screepy.app
dist/Screepy.app/Contents/MacOS/screepy open            # starts the daemon through LaunchServices
tools/release.sh                                        # dist/Screepy-<version>-arm64.zip, its SHA-256, dist/screepy.rb
cargo run -p screepy-mac --example spike1_screenshot    # the early experiments
```

What can be checked from Linux:

- GPUI 0.3.0 builds with its Linux backend, so `app.rs` and `ui/` compile, pass clippy and
  run in GPUI's headless test context there. `platform::host::Host` is implemented by a
  stub outside macOS.
- The objc2 crates are plain Rust, so the wrappers in `platform/` type-check for
  `aarch64-apple-darwin` without an Apple SDK as long as GPUI is left out
  (`--no-default-features`).
- Both together (`cargo clippy -p screepy-mac --all-targets --target aarch64-apple-darwin`)
  stop in `gpui_platform_apple`, whose build script compiles Metal shaders with `xcrun
  metal` and does nothing on a non-Apple host. With an empty `shaders.metallib` placed by
  hand in that crate's `target/aarch64-apple-darwin/debug/build/gpui_platform_apple/*/out/`
  the whole application type-checks for macOS. That is a type check, not a build.
- Linking and running need a Mac.

## Module map

| Path | Role |
| --- | --- |
| `crates/screepy-core/` | Platform-independent code, mostly copied from the Linux repository (`UPSTREAM.md`). No GTK, Wayland or AppKit, no `cfg(target_os)` |
| `…/src/geom.rs`, `shot.rs` | `Point`, `Rect` (logical), `PixelRect` (device), `crop`, handles; `Kind`, `Mode`, `ShotResult`, `Area` |
| `…/src/overlay.rs` | The selection overlay as a pure state machine (`Model`): phases, modes, drag and handles, keys, loupe placement, bar state, the capture `Plan` |
| `…/src/config.rs`, `config/` | TOML config, defaults, clamping, settings table, `check`, `template`; `file`: check report, template creation, polling watcher |
| `…/src/keys.rs` | Shortcut strings (`option+shift+1`): parsing, display, slots |
| `…/src/takeover.rs` | Who answers cmd+shift+3, 4 and 5 (macOS, nobody, Screepy) from macOS's symbolic hot keys, and writing them into `[keys]` without losing the file's comments |
| `…/src/theme.rs` | Ecu Slate tokens (light/dark), metrics, inks, strokes, overrides, `Theme::resolve_with` |
| `…/src/i18n.rs` | `Strings` tables, English and Turkish; `init(system_locale)`, environment variables override |
| `…/src/ipc/` | `Command`, `Reply` (wire format), `parse_args`, `socket_path`; `server` (lock, accept loop, handler as a parameter), `client` (daemon starter as a parameter, stale version warning), `scratch` |
| `…/src/cli.rs` | clap definition and help texts, mapping to `ipc::Command`; completions and man pages generated from the definition |
| `…/src/report.rs`, `setup.rs`, `service.rs` | The bug report (`Facts`, `render`, `redact`, install method), the text of `setup`, the states and sentences of start at login |
| `…/src/deliver.rs`, `notify.rs`, `hint.rs` | Storing a photo (file + PNG for the clipboard), failure texts, the first-use tip |
| `…/src/editor/mark.rs` | Annotation model, hit testing, snapping, undo history |
| `…/src/editor/draw.rs`, `text.rs`, `raster.rs` | Marks as drawing primitives (paths with fill or stroke, pixelate blocks, solid fills); glyph outlines of the embedded font (`ttf-parser`); `flatten` paints the primitives onto the capture with `tiny-skia`, plus `pixelate` and `redact` |
| `…/src/editor/model.rs`, `bar.rs` | `Editing`: the annotation editor as a state machine (tools, colour and size, text entry, selection, undo, colour picker); layout and placement of the edit bar |
| `…/src/clipboard.rs` | `Clip` (what to copy), `Snapshot` of the earlier clipboard, `Ledger` (restore only while the change count is still ours) |
| `…/src/window.rs` | The `window` command: `Query`, `select`, `listing`, saving to the folder, a file or a scratch PNG for standard output |
| `…/src/scroll/` | `stitch` (scrolling capture stitcher), `place` (control placement), `work` (the capture loop with the grab as a parameter, `Panel`: what the control shows), `ScrollRequest` |
| `…/src/record/` | `RecordRequest`, `Session` (recorder state machine: countdown, phases, stop rules, microphone switch, notices), `Audio` and its fallback, `MicView`, stream `shape` (source rectangle, size, fps, bit rate and its limit), indicator `seat`, spotlight geometry; `gif`: streaming GIF writer; `mix`: the mixer that puts system sound and microphone on one 48 kHz stereo timeline |
| `…/src/capture/` | `OutputInfo`, `bounds`, `compose`, `sharpest`; `pixels` (BGRA frames, cropping, joining displays); `desk` (window list filtering, focused display) |
| `…/src/pins/`, `result_card/` | Pin placement maths, image loading, `pins/model.rs` (one pin: zoom, resize, opacity, click-through, keys, menu entries); thumbnail cropping, the card's gesture rules and `Gesture` state |
| `…/src/history/` | The capture history: `Store` (index file, thumbnails, private copies of copy-only captures, `add`, `prune`, `forget_file`, `sweep`, `result` for a restore), `Kind`, `Filter`; `time` (relative ages, when the text changes next, expiry); `panel` (the panel as a pure `Model`: selection, filters, keys, menus, plus its frame on each screen edge (`history.position`), thumbnail slot and animation timing); `resize` (the size the user gave the panel: limits per display, the card scale that follows a strip's height or a column's width, which edges drag and by how much, and `Sizes`, one size per orientation in `panel.json`) |
| `…/src/ocr/` | `vision` (tesseract codes to BCP-47, Vision observations to the word model, the dotted capital I rule), `model` (words, lines, selection), `mixed` (CJK + Latin merge), excerpts of `models` and `paddle` |
| `…/src/files.rs`, `log.rs`, `tools.rs` | Folders and file names, encoding, runtime/log directories; log file with rotation; missing-tool errors |
| `…/src/ui/anim.rs` | Easing curves |
| `crates/screepy-mac/` | The application: binary `screepy`, library `screepy_mac` |
| `…/src/main.rs` | Entry: locale and runtime directory, then daemon, client, `config`, `log` (with the report), `setup`, `restart`, completions or man pages |
| `…/src/app.rs` (feature `ui`) | `Daemon`: events from the socket, shortcuts, menu and config watcher; `open`, `screen`, `dispatch`, delivery, reload, permission window, quit |
| `…/src/app/record.rs`, `scroll.rs`, `windows.rs` | The recorder (windows, countdown, start with audio fallback, stop, result) and the scrolling capture (windows, worker thread, saving) as `impl Daemon` blocks; `Slot`, full-display click-through windows, small bars and their placement |
| `…/src/app/history.rs` | The capture history as an `impl Daemon` block: recording a capture, pruning at start and every five minutes, the panel window (open on the pointer's screen at the edge `history.position` names, blur and rounded corners, fade, focus back to the application that was in front), applying the frame of a resize and saving the size, restore, copy, open, reveal, remove, clear |
| `…/src/menu.rs`, `logsink.rs` | Menu bar entries and their ids; a `log` sink that sends GPUI's warnings to screepy's log |
| `…/src/platform/` | The only place that talks to Apple frameworks. Narrow functions that take and return Rust types; no GPUI |
| `…/platform/host.rs` | `Host`: everything the app asks of the system (`Sys` is `sys::Mac` on macOS, `stub::Stub` elsewhere); `Display`, `Frame`, `MenuEntry` |
| `…/platform/sys.rs`, `stub.rs` | The two `Host` implementations |
| `…/platform/displays.rs` | Active displays (`CGDisplayBounds`, pixel size from the display mode), pointer position, on-screen window list |
| `…/platform/capture.rs` | ScreenCaptureKit screenshots: BGRA frames of every display with a cached `SCShareableContent`; the RGBA helpers of the spikes |
| `…/platform/status_item.rs` | `NSStatusItem` with an `NSMenu`; the template image from `assets/logo/MenuBarTemplate*.png`; picks arrive as ids |
| `…/platform/shortcuts.rs` | Reads macOS's own screenshot shortcuts from `com.apple.symbolichotkeys` |
| `…/platform/hotkey.rs`, `keycodes.rs` | Carbon `RegisterEventHotKey` (hand-written FFI); virtual key codes and modifier bits (pure, tested) |
| `…/platform/window.rs` | `NSWindow` behind a `raw-window-handle`: window number, level, `fill_screen` (drops the Titled bit, frame = screen frame), `frost` (rounds the blur view of a blurred window with a mask image and keeps the window shadow), `app_of` (bundle id and name of a process), `app_name` (name of a running application from its bundle id) |
| `…/platform/icons.rs` | An application's icon as RGBA pixels, from its bundle id through `NSWorkspace` |
| `…/platform/launch.rs`, `signals.rs` | Starting the daemon and a text editor with `/usr/bin/open`; SIGINT/SIGTERM/SIGHUP |
| `…/platform/coords.rs` | AppKit (bottom-left origin) to CG/screepy (top-left origin) conversion, points to pixels. Pure, tested on Linux |
| `…/platform/permissions.rs` | Screen Recording preflight and request |
| `…/platform/clipboard.rs`, `drag.rs` | `NSPasteboard` read, write and restore with `changeCount`; `NSDraggingSource` for dragging the saved file out of the result card |
| `…/platform/spaces.rs`, `notify.rs` | Active Space change notification; notification authorization at start and the notification settings as text |
| `…/platform/login.rs`, `system.rs` | Start at login through `SMAppService.mainApp`; system version and hardware model for the report |
| `…/platform/vision.rs` | `VNRecognizeTextRequest` (accurate) with per-word boxes, `VNDetectBarcodesRequest` for QR codes |
| `…/platform/stream.rs` | `SCStream` for one rectangle of one display, own windows left out, to an MP4 writer or the GIF writer; system audio, microphone (muted by silence), end of stream by the system; repeated stills of a rectangle for the scrolling capture |
| `…/platform/writer.rs` | `AVAssetWriter`: H.264 with an average bit rate and a hard limit, one AAC track (the system sound as it arrives, or the mix of system sound and microphone from `record/mix.rs`), end time of the last frame |
| `…/platform/mic.rs` | Microphone authorization status and request |
| `…/platform/runloop.rs`, `reply.rs` | Run loop helpers of the spikes; completion handler plumbing (channel wait with a timeout, `NSError` text) |
| `…/src/ui/` (feature `ui`) | GPUI side, no objc2: `editor` (annotation painting and the edit bar inside the overlay), `card` (result card window), `pin` (one window per pinned image), `record` (recording indicator and spotlight windows), `scroll` (scrolling capture control and outline), `overlay` (one `SurfaceView` per display over a shared `Model`), `widgets` (toolbar, buttons, pill, tooltip), `permission`, `shortcuts` (who answers cmd+shift+3, 4 and 5), `history` (the capture history panel: header with filters, the strip or column of cards, hover tools, animations, and the edit mode in which the edges away from the screen edge are dragged to resize the panel), `panel::overlay_options`, `assets` (SVG icons), `style` |
| `…/examples/spike*.rs` | Phase 0 spikes |
| `assets/icons/` | SVG icons copied from the Linux repository, plus `history.svg`, `more.svg` and `resize.svg` drawn for the capture history |
| `bundle/` | `Info.plist`, `entitlements.plist` |
| `tools/` | `bundle.sh` (bundle with icon, man pages and completions), `sign.sh`, `release.sh` (ad hoc signed archive, checksum, cask), `make-icon.sh`, `upstream-diff.sh` (+ `upstream-files.txt`) |
| `packaging/homebrew/` | The cask and the README of the Homebrew tap |
| `site/` | The website, https://erencanucarr.github.io/screepy-mac/: the landing page `index.html` and the guide under `docs/` (one page per topic, `search.js` as its search index). The settings anchor tests read `docs/configuration.html`; `.github/workflows/pages.yml` publishes the folder |

Clipboard images, notifications and the system appearance go through GPUI.

## Dependencies

- `gpui`, `gpui_platform` `=0.3.0` (Apache-2.0). The API is 0.x and breaks between
  releases, so the version is exact. Behind the default feature `ui`, so the platform
  layer can be checked without it.
- `objc2` 0.6, `block2` 0.6, `dispatch2` 0.3 and the framework crates at `=0.3.2`. GPUI
  pins `objc2-foundation`, `objc2-core-foundation`, `objc2-core-graphics` and others to
  exactly 0.3.2; the family must move together with GPUI.
- Rust 1.100.1 in `rust-toolchain.toml` (GPUI itself builds with 1.100.0). The core alone
  is also tested with the 1.99 toolchain of the default dev shell.

## Data flow (phase 1)

```
screepy open ──socket──▶ ipc thread ──async-channel──▶ main thread: Daemon::dispatch
shortcut (Carbon) / menu pick (NSMenu) ──────────────▶ the same channel
   Daemon::open
     ├─ background executor: Host::capture (BGRA frame per display, no cursor),
     │                       Host::windows, Host::pointer
     ├─ core: desk::window_rects, overlay::Model::new
     ├─ one GPUI pop-up window per display (SurfaceView over the shared Model),
     │  then Host::fit_overlay outside any GPUI borrow
     └─ keys and pointer events → Model → Outcome::{Cancel, Fire(Plan)}
   Daemon::finish
     ├─ crop the frozen frames (core pixels::crop_desktop), or wait and capture again
     └─ background: deliver::store_photo → clipboard PNG + notification on the main thread
```

GPUI and AppKit run on the main thread. Blocking work (capture, encoding) runs on GPUI's
background executor and reports back to the main thread. `freezing`, `freeze_gen` and
`pending_mode` work as on Linux: commands that arrive while the frames are being captured
are folded into the overlay that is about to open, and `cancel` invalidates the capture.
Completion handlers of Apple frameworks arrive on arbitrary queues: `platform` turns them
into a channel receive with a timeout, so nothing above `platform` sees a block or a
delegate. Later phases add the recorder and the scroller behind `Outcome::Fire`,
as in the Linux repository.

## Data flow (phase 2)

```
selection in photo mode ──▶ Model::editor (core Editing): tools, marks, text, undo
   draw:  mark ─ editor/draw::prims ─▶ ui/editor paints GPUI paths, blocks and fills
   save:  Outcome::Fire(Plan { marks, copy_only }) ─▶ crop ─▶ editor/raster::flatten
          ─▶ deliver::store_photo ─▶ Daemon::copy (clipboard + Ledger) ─▶ Daemon::show_card
   pin:   Outcome::Pin(Plan)  ─▶ flatten ─▶ deliver::store_pin ─▶ Daemon::pin_file
   text:  Outcome::Ocr(Plan) or Fire(kind Text) ─▶ scratch PNG ─▶ Host::ocr (Vision)
          ─▶ ocr/vision::doc ─▶ copy the text ─▶ card
   qr:    Fire(kind Qr) ─▶ scratch PNG ─▶ Host::qr_codes ─▶ copy as concealed text ─▶ card
result card (ui/card, own pop-up window) ─ CardAct ─▶ Daemon::card_act
   open, reveal (GPUI), copy, pin, delete (restore the clipboard, remove the files),
   drag out (Host::drag_file; the end of the drag comes back as Event::DragEnded)
pin (ui/pin, own pop-up window, core pins::model::Pin) ─ PinEvent ─▶ Daemon::pin_event
   Changed ─▶ Host::set_frame, set_alpha, set_click_through
   Menu    ─▶ Host::popup_menu (NSMenu, outside any GPUI borrow) ─▶ Event::Menu(id) ─▶ pin_cmd
   click-through pins: a timer asks Host::pointer and lets the badge catch clicks again
screepy window … ──socket──▶ Daemon::window (background): Host::toplevels, window::select,
   Host::capture_window, window::deliver ─▶ Reply { text | data } ─▶ the client prints it
before every capture: pins turn transparent (Host::conceal), the card closes
```

## Data flow (phase 3)

```
selection in video or GIF mode ──▶ Outcome::Record(RecordRequest) ─▶ Daemon::record
   windows: spotlight (full display, click-through) and indicator (record::seat)
   timer:   record::Session::tick ─ countdown ─▶ begin_rec
   start:   record::shape ─▶ RecordSpec ─▶ Host::record_start on a background thread;
            microphone permission first; on failure Audio::degrade and another try
   frames:  SCStream ─▶ platform/stream Output ─▶ writer (MP4) or core GifWriter (GIF)
   sound:   system sound alone ─▶ writer as it arrives; with the microphone both go
            through record::mix::Mixer ─▶ one stereo track
   stop:    indicator, `screepy stop`, `open|record|gif`, the menu, the system
            ─▶ Host::record_stop ─▶ copy the file, card, rec_no_audio / rec_no_mic notice
selection in scroll mode ──▶ Outcome::Scroll(ScrollRequest) ─▶ Daemon::scroll
   windows: outline (full display, click-through) and control (preview, status, done, cancel)
   worker:  thread `screepy-scroll`: scroll::work::work(Host::region_grab, …)
            ─ Update ─▶ Event::Scroll ─▶ Panel, preview
   done:    sheet ─▶ deliver::store_scroll ─▶ clipboard ─▶ card
a window that closes is released 400 ms later by an empty event (Host::end_turn): AppKit
only autoreleases it, and a daemon driven by commands gets no event that ends the turn
the stream and the stills leave Screepy's own windows out by their window numbers
(platform/capture::filter_without), so indicator, spotlight, control and outline never
appear in a recording or a stitched image
```

## Data flow (capture history)

```
a photo, scrolling capture, video or GIF is delivered ─▶ Daemon::remember(ShotResult)
   ─▶ history::New (kind, file, source application, screen, area)
   ─▶ background: Store::add ─ copies what the history must own (a copy-only capture,
      a recording's still), writes <id>-thumb.png and index.json
text and QR results are not captures and are not recorded
`screepy history`, keys.history, the menu ─▶ Daemon::toggle_history
   ─▶ background: Store::prune, items and thumbnails ─▶ ui::history::HistoryView in a
      blurred pop-up window on the pointer's display, inside its visible frame at the edge
      history.position names, at the size saved for that orientation
      (history::resize::frame)
   resize button or More ▸ Resize Panel ─▶ edit mode: a dragged edge ─▶ history::resize
      (drag, clamp, place) ─▶ Signal::Frame ─▶ Host::set_frame; on release or Reset
      ─▶ Signal::Sized ─▶ Sizes::save (panel.json)
   keys and clicks ─▶ history::panel::Model ─▶ Signal::Act ─▶ Daemon::history_act
   restore: Store::result ─▶ ShotResult { restored } ─▶ Daemon::show_card
   remove, clear, expiry: Store deletes its own files only, never a saved capture
Delete on a result card ─▶ Store::forget_file, so no entry points at a deleted file
start, every 5 minutes, opening the panel, a config reload ─▶ Store::prune(history.hours)
```

## Coordinate systems

- **Logical pixels** are macOS points. screepy's model is unchanged: origin top-left, y
  down, overlay coordinates relative to the bounding box of all displays
  (`capture::bounds`). `Rect`, `Point`, `Area::rect` and `OutputInfo` are logical.
- **Quartz / ScreenCaptureKit** (`CGDisplayBounds`, `SCDisplay.frame`, window bounds):
  origin top-left of the primary display, y down. This matches screepy's model; displays
  left of or above the primary have negative coordinates. Unverified, spike 1b.
- **AppKit** (`NSScreen.frame`, `NSWindow.frame`, `NSEvent.mouseLocation`): origin
  bottom-left of the primary display, y up. Convert at the boundary with
  `platform::coords::flip_rect(primary_height, rect)`; nothing outside `platform` handles
  AppKit coordinates.
- **Device pixels**: the captured frame (sRGB, BGRA in memory for GPUI, converted to RGBA8 when cropped). `PixelRect` is device
  pixels. Scale = frame width / logical width = `SCContentFilter.pointPixelScale`
  (`NSScreen.backingScaleFactor`); never assume an integer. Convert with `geom::crop`.
- `SCStreamConfiguration`: `sourceRect` in points relative to the display, `width` and
  `height` in pixels. Unverified, spike 3.

## Permissions

- **Screen Recording** is required. `platform::permissions` wraps
  `CGPreflightScreenCaptureAccess` and `CGRequestScreenCaptureAccess`.
- TCC grants the permission to a code signature. An ad-hoc signature changes on every
  build, so development uses a stable self-signed identity (`tools/sign.sh`,
  `SCREEPY_SIGN_IDENTITY`). The release is signed ad hoc all the same (no Developer ID,
  see `DECISIONS.md`), so an installed Screepy asks for its permissions again after every
  update.
- A process started from a terminal is expected to borrow the terminal's permission
  ("responsible process"). The plan therefore does every capture in the daemon inside the
  bundle and starts the daemon through LaunchServices (`platform::launch`), also for `screepy window`.
  Spike 5 confirmed this; a missing permission opens a small window that points to System Settings.
- **Microphone**: `NSMicrophoneUsageDescription` in `Info.plist` and the `audio-input`
  entitlement under the hardened runtime. Asked for when the first recording with the
  microphone starts (`platform::mic`); without it the recording goes on without the
  microphone and a notification says so.
- **Start at login** is a login item of the bundle itself (`SMAppService.mainApp`,
  `platform::login`). The daemon registers it, because the registration belongs to the
  bundle of the calling process. A bare launch of the bundle is the daemon
  (`cli::launched_as_app`): `__CFBundleIdentifier` names the bundle, or the parent process
  is launchd.
- The states of these permissions in `screepy log --report` come from the daemon
  (`Command::Facts`); the command itself would see the terminal's.
- **Accessibility** and **Input Monitoring** are not needed: shortcuts use Carbon hot keys,
  and screepy sends no synthetic input.

## Directories

| Purpose | Path |
| --- | --- |
| Config | `$XDG_CONFIG_HOME/screepy/config.toml` when set, else `~/Library/Application Support/screepy/config.toml` |
| Log | `~/Library/Logs/screepy/screepy.log` |
| Socket, scratch files | `<DARWIN_USER_TEMP_DIR>/screepy-<uid>/` (from `confstr`, independent of the environment); socket `screepy.sock`. Without that root (non-macOS): `$XDG_RUNTIME_DIR`, else `$TMPDIR/screepy-<uid>/` |
| Models, other data | `~/Library/Application Support/screepy/` |
| Capture history | `~/Library/Application Support/screepy/history/`: `index.json`, and per entry `<id>-thumb.png`, `<id>-still.<ext>` (videos and GIFs) and `<id>.<ext>` (the copy of a capture that was only copied). Only these files are ever deleted by the history. `panel.json` beside them holds the size the panel was resized to, one for the strip and one for the column |
| Screenshots, recordings | `~/Pictures/<Screenshots>`, `~/Movies/<Screen Recordings>` (names from `i18n`) |

## Conventions

The Linux repository's conventions apply:

- English code, UI and docs; Turkish only in `i18n.rs`.
- No comment lines except short `// ---- section` dividers.
- No `unwrap()` on runtime paths; unit tests for pure logic.
- Report errors with `log_error!` / `log_warn!` so they reach the log file. Never log
  clipboard, OCR or QR contents.
- Colours only from theme tokens; annotation colours from `theme.inks`.

Added here:

- `unsafe` and Objective-C types stay inside `crates/screepy-mac/src/platform/`.
- `crates/screepy-core` takes no platform dependency and no `cfg(target_os)`; change it
  only for what `UPSTREAM.md` records.
- Mark every macOS behaviour that has not been observed on a Mac as unverified in the docs.
