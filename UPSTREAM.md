# Upstream

`crates/screepy-core` is a copy of the platform-independent modules of
[screepy](https://github.com/erencanucarr/screepy) (Linux, Wayland). The Linux repository
is not a dependency and is never modified from here; changes are carried over by hand.

Repository: `https://github.com/erencanucarr/screepy`, branch `main`
Commit: `34d07f64973671135de11df6991f25fb6b84670e` (`34d07f6`, version 0.1.15)

## Staying in sync

```sh
tools/upstream-diff.sh                 # commits and diffstat upstream since the pin, copied files only
tools/upstream-diff.sh -p              # the same as a patch
tools/upstream-diff.sh --local         # changed line count of each local copy against the pinned file
tools/upstream-diff.sh --local -p      # the local changes as a diff
```

The script reads the file pairs from `tools/upstream-files.txt` and the pin from the
`Commit:` line above. After porting upstream changes, move the pin to the new commit and
update the table below.

Rules for the core: no GTK, Wayland or AppKit, no `cfg(target_os)`, tests run on Linux and
macOS. Keep upstream paths and names where possible so upstream patches apply with little
editing.

## Copied files

Paths on the left are in the Linux repository, the copies live under
`crates/screepy-core/src/` unless stated otherwise.

| Upstream | Copy | Changes |
| --- | --- | --- |
| `src/geom.rs` | `geom.rs` | none |
| `src/shot.rs` | `shot.rs` | `Area` derives `PartialEq` (the overlay plan is compared in tests); `ShotResult.restored` marks a card reopened from the capture history |
| `src/editor/mark.rs` | `editor/mark.rs` | none |
| `src/scroll/stitch.rs` | `scroll/stitch.rs` | none |
| `src/scroll/place.rs` | `scroll/place.rs` | none |
| `src/pins/place.rs` | `pins/place.rs` | none |
| `src/result_card/thumb.rs` | `result_card/thumb.rs` | `make` is split: `shrink` reduces the visible part straight from the decoded pixels (`imageops::thumbnail` from half size down, no cropped copy); `still_size` says how large a recording's still has to be for the card; `shrink_to` is `shrink` for any box, used for the history thumbnails |
| `src/ocr/model.rs` | `ocr/model.rs` | none |
| `src/ocr/mixed.rs` | `ocr/mixed.rs` | none |
| `src/config/check.rs` | `config/check.rs` | knows `Kind::Shortcut` (warns about shortcuts that cannot be registered); one test word changed because `keys` is a section now |
| `src/tools.rs` | `tools.rs` | none |
| `src/capture/span.rs` | `capture/span.rs` | `OutputInfo` is imported from `super` instead of `crate::compositor` |
| `src/compositor/mod.rs` | `capture/mod.rs` | only the `OutputInfo` struct; the `Compositor` trait and backends are not copied |
| `src/i18n.rs` | `i18n.rs` | `init(system)` added: the platform passes the system locale, `LC_ALL`/`LC_MESSAGES` still win when set, `LANG` only when the system names no language (macOS sets `LANG` from the region, not the interface language); `t()` falls back to the environment when `init` was not called. Upstream strings untouched; a `mac` table (`i18n::Mac`: menu bar, permission window, overlay hint, shortcut error) was added in both languages; the capture history strings (`menu_history`, `hist_*`) in `Mac` |
| `src/config.rs` | `config.rs` | file watcher (`watch`, `gio::FileMonitor`) and the `gtk4` import removed; `pub mod edit` removed (`config/edit.rs` is not copied); `Config::dir` honours an absolute `$XDG_CONFIG_HOME` before `dirs::config_dir()` (`~/Library/Application Support` on macOS); `Keys` section (`keys.open`, `keys.screen`) with its sanitising; `pub mod file` (check report, template creation, polling watcher); `[history]` with `hours` (0 to 720, default 24), `position` (`Position`: top, bottom, left, right) and `keys.history` (default `option+shift+h`) |
| `src/config/settings.rs` | `config/settings.rs` | `include_str!` path of the guide (`site/docs/configuration.html`); `Kind::Shortcut` and the two `keys.*` settings (35 settings); rows for `history.hours`, `history.position` and `keys.history` |
| `src/config/template.rs` | `config/template.rs` | same fixture path; `GUIDE` points at the macOS configuration page, `https://erencanucarr.github.io/screepy-mac/docs/configuration.html`; the test compares themes with `==` instead of their CSS; `[keys]` in the expected headers; the template has the `[history]` table |
| `src/theme.rs` | `theme.rs` | GTK parts removed: `Color::rgba`, `Color::css`, `Theme::rgba`, `Theme::css`, CSS provider (`PRIORITY`, `install`), system colour scheme watching (`watch_system`, `gnome_scheme_is_dark`, portal and gsettings). `Metrics` and `Theme` derive `PartialEq`; three tests check fields or equality instead of the CSS text; the gsettings assertions are dropped |
| `src/ipc/mod.rs` | `ipc/mod.rs` | wire format, `parse_args`, `USAGE`. `socket_path` is `<runtime dir>/screepy.sock` (`SOCKET`), without `$WAYLAND_DISPLAY`; `Command::History` (`history`) toggles the capture history |
| `src/ipc/server.rs` | `ipc/server.rs` | the command handler is a parameter (`listen(handler)`, `listen_at`), it runs on the socket thread and the platform forwards to its main loop; no GLib. Refuses socket paths over 103 bytes (`sun_path` on macOS) |
| `src/ipc/client.rs` | `ipc/client.rs` | starting the daemon is a parameter (`send(cmd, start)`), the platform starts it through LaunchServices; waits 10 s; no systemd or `current_exe` spawn. The stale daemon warning names `screepy restart`; `restart` (send `quit`, wait until the socket is gone and the lock is free, start, ping) replaces upstream's advice to restart the systemd unit |
| `src/ipc/scratch.rs` | `ipc/scratch.rs` | none |
| `src/cli.rs` | `cli.rs` | macOS help texts, `SHORTCUTS`/`ENVIRONMENT`/`FILES` sections; `completions`, the hidden `manpage`, `setup`, `service` and `log --report` as upstream, `restart` added; no `models`; `launched_as_app`, `BUNDLE_ID` added; a test keeps the man page list of the Homebrew cask equal to the commands; `history` added |
| `src/hint.rs` | `hint.rs` | tip text points at the menu bar item and `[keys]`; the marker lives in `files::data_dir()` |
| `src/notify.rs` | `notify.rs` | `detail`, `with_hint` only, plus `failure` returning the body and `headline`, and `alerts` (the notification settings as one line for the log and the report); sending is the platform's job |
| `src/deliver.rs` | `deliver.rs` | `store_photo` only, split into `store_photo_in` (testable) and returning the PNG for the clipboard instead of copying; no GTK futures, clipboard or result card. `store_scroll` is the saving half of upstream `scroll/mod.rs::save` |
| `src/ui/overlay/mod.rs`, `view.rs`, `bar.rs` | `overlay.rs` | rewritten as a pure state machine (`Model`): phases, modes, drag and handles, keys, loupe placement, capture plan, bar state. No GTK; frames are described by size only. `fire` hands recordings and scrolling captures out as `Outcome::Record` and `Outcome::Scroll` (`single_output` as upstream); `hint_text` copied from `bar.rs`. `Prefs::fresh`: unlike upstream, the sound and microphone switches are not carried to the next overlay (see `DECISIONS.md`) |
| `src/pins/load.rs` | `pins/load.rs` | `probe` no longer falls back to gdk-pixbuf |
| `src/ocr/models.rs` | `ocr/models.rs` | excerpt: `DET` and `Script` with the two tests that only need them (the round-trip test no longer checks `ASSETS`). Downloading, checksums and search paths are not copied |
| `src/ocr/paddle.rs` | `ocr/paddle.rs` | excerpt: `is_tight` only (used by `ocr/model.rs`). The PP-OCRv5 pipeline is not copied |
| `src/files.rs` | `files.rs` | `state_dir` replaced by `log_dir` (`~/Library/Logs/screepy`) and `data_dir` (`dirs::data_dir()/screepy`); the videos fallback folder is `Movies`; `set_temp_root` pins the runtime directory to `<root>/screepy-<uid>` regardless of the environment |
| `src/log.rs` | `log.rs` | log directory is `files::log_dir()`; `run` takes the report as a closure, since the binary collects the facts; error text names the log directory |
| `src/report.rs` | `report.rs` | `redact` and the layout of the report kept; the facts are the macOS ones (system version, hardware model, displays, permissions, install method from the path and the Caskroom, `brew` and `skhd` as tools). `redact` also masks every name under `/Users` and keeps `/Users/Shared`. The permission rows come from the daemon |
| `src/setup.rs` | `setup.rs` | rewritten: no compositor to write binds for. Prints the registered shortcuts, how to turn off the macOS screenshot shortcuts, and examples for skhd, Raycast and the Shortcuts app; lists `keys.history` |
| `src/service.rs` | `service.rs` | the three steps and their wording only; the systemd unit is replaced by `SMAppService` in `crates/screepy-mac/src/platform/login.rs` |
| `src/ui/anim.rs` | `ui/anim.rs` | easing curves and `lerp` only; `Anim` and `Timer` (glib timers) are not copied |
| `site/index.html`, `site/style.css` | `site/` (repository root) | replaced by the macOS site; only the settings anchors, the theme tables and the template block in `site/docs/configuration.html`, which the tests read, follow the Linux guide |
| `LICENSE` | `LICENSE` (repository root) | none |

Unit tests came along with every file: 152 tests in phase 0. Not carried over: the 8 tests of
`ocr/paddle.rs` and 3 of `ocr/models.rs` that exercise code outside the excerpts.

Phase 1 ported `ipc/{server,client,scratch}.rs`, `cli.rs`, `hint.rs`, `notify.rs`, the
storing half of `deliver.rs` and the overlay state with their tests, adapted as listed.

Phase 2 ported, each rewritten around a pure state machine and with its tests:

| Upstream file | Here | Changes |
| --- | --- | --- |
| `src/editor/mod.rs` | `editor/model.rs` | the editor layer as `Editing`, without GTK: tools, colour and size, text entry, selection move and resize, undo, picker, key map (Ctrl or Cmd) |
| `src/editor/render.rs` | `editor/draw.rs`, `editor/raster.rs`, `editor/text.rs` | `blocks`, `pixelate`, `cover`, `solid`, `redact` copied with their tests; drawing rewritten as primitives painted by `tiny-skia` (flatten) or GPUI (screen); text as `ttf-parser` outlines instead of pango |
| `src/editor/bar.rs` | `editor/bar.rs` | layout choice (full, compact, stacked) and placement only; the widgets are in `crates/screepy-mac/src/ui/editor.rs` |
| `src/result_card/mod.rs` | `result_card/mod.rs` | the gesture rules copied with their tests; `Gesture` replaces the GTK controllers; no animations; `status_of` says "From the history" for a restored card |
| `src/clipboard.rs` | `clipboard.rs` | idea only (snapshot, restore while the clipboard is still ours); rewritten for `NSPasteboard` change counts |
| `src/pins/layer.rs`, `menu.rs` | `pins/model.rs` | one pin as `Pin`: zoom, corner resize, opacity, click-through, keys, menu entries |
| `src/window.rs` | `window.rs` | `Query`, `Output`, `Request`, `select`, `listing`, saving, with the tests; capture and the standard output path moved to the daemon |
| `src/qr.rs` | `deliver.rs` (`scratch_image`) | only the scratch image helper; reading is Vision |
| `src/ui/widgets.rs` | `crates/screepy-mac/src/ui/widgets.rs` | `Swatch`, size dots and the size stepper redrawn with GPUI |
| `assets/logo/screepy.svg` | `assets/logo/screepy.svg` | none; `AppIcon.svg` is derived from it |
| `assets/logo/screepy-symbolic.svg` | `assets/logo/screepy-symbolic.svg` | none; `MenuBarTemplate.png` and `MenuBarTemplate@2x.png` are rendered from it by `tools/make-icon.sh` |

Phase 3 ported the recorder and the scrolling capture:

| Upstream file | Here | Changes |
| --- | --- | --- |
| `src/record/mod.rs` | `record/mod.rs` | copied with their tests: `RecordRequest`, `Audio` (`degrade`, as `Lost`), `MicView`, `Why`, `mic_tip`, `clock`, `spot`, `spot_shows`, `blend`, `marks`, `rim`. The `Recorder` and its GTK `Session` became a pure `Session` (phases, countdown, stop rules, microphone switch, the notice after saving). Not copied: everything around wf-recorder, gpu-screen-recorder, PipeWire and ffmpeg. New: `video_size`, `bit_rate`, `rate_cap`, `gif_fit` / `gif_size`, `shape`, `seat`, `STOPPED_EARLY` |
| `src/record/mod.rs` (`MIX_FILTER`, ffmpeg `amix` + `alimiter`) | `record/mix.rs` | replaced: a mixer in Rust that places the buffers of both sources on one 48 kHz stereo timeline by their time stamps, resamples, sums and limits at 0.9 |
| `src/record/mod.rs` (`gif_filter`, ffmpeg) | `record/gif.rs` | replaced: a GIF writer in Rust (`gif` crate) that encodes frame by frame |
| `src/scroll/mod.rs` | `scroll/mod.rs`, `scroll/work.rs` | `ScrollRequest`; the worker loop (`work`, `pause`, `RUN`/`DONE`/`CANCEL`) with the capture as a parameter and events as a callback; the session's text rules as `Panel`. The windows are in `crates/screepy-mac/src/ui/scroll.rs` |
| `src/scroll/surface.rs` | not copied | layer-shell helpers; `crates/screepy-mac/src/app/windows.rs` does this job |

All 36 icons from `assets/icons/`
are copied unchanged to `assets/icons/` at the repository root; `history.svg` and `more.svg`
there are local.

## Local only

Core modules with no upstream file: `keys.rs` (shortcut strings), `takeover.rs` (who answers
cmd+shift+3, 4 and 5, and writing them into `[keys]`), `capture/pixels.rs`
(BGRA frames, cropping, joining displays), `capture/desk.rs` (window list filtering, focused
display), `config/file.rs`, `ocr/vision.rs` (Vision results to the word model), `ui/cursor.rs`
(cursor shapes drawn in the overlay), `history/` (the capture history: store, retention,
relative times and the panel model; upstream has no history).

## Not copied yet

Portable with small changes:
`src/config/edit.rs` (the interactive edit loop),
`src/ocr/{paddle,models,engine}.rs`, `src/ocr/layer.rs` (the selectable text layer).
