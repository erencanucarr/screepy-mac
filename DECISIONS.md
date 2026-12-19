# Decisions

Design questions of the port and their answers. Three states:

- **Confirmed**: the owner said so.
- **Provisional**: the plan's recommended default, used so that phase 0 could start. The
  owner has not answered yet; changing one of these is expected and cheap at this stage.
- **Open**: no answer and no assumption. Nothing in the repository depends on these yet.

## Confirmed

| # | Question | Decision |
| --- | --- | --- |
| 3 | CPU architecture | Apple Silicon only (`aarch64-apple-darwin`), no universal binary |
| - | Repository | `erencanucarr/screepy-mac` for the code and its releases, `erencanucarr/homebrew-tap` for the tap; the install command reads `brew install --cask erencanucarr/tap/screepy` |
| 4, 5, 17 | Distribution | Homebrew only, from the project's own tap. No Apple Developer ID, so no notarization; no disk image; no Sparkle or other update mechanism, `brew upgrade` is the update. The release is a zip of the ad hoc signed bundle (`tools/release.sh`, `.github/workflows/release.yml`, `packaging/homebrew/Casks/screepy.rb`). Accepted consequences: the cask has to remove the quarantine attribute, because Gatekeeper refuses an application that is not notarized; and macOS asks for the Screen Recording and Microphone permissions again after every update, because an ad hoc signature differs from build to build and the permission is tied to it |
| 16b | Versioning | The Mac port counts its own versions, `0.x`, starting at `0.1.0`; it does not follow the Linux numbers. `UPSTREAM.md` names the Linux commit and version the core was ported from, `CHANGELOG.md` repeats it per release. A release is the tag `v<version>`; `tools/release.sh` refuses a tag that differs from the version in `Cargo.toml` or a version without a section in `CHANGELOG.md`. While the port is at `0.x` a minor step may change behaviour |
| 7 | Default shortcuts | screepy registers its own: `option+shift+1` opens the overlay, `option+shift+2` captures the screen; an empty string turns one off. Tested on the Mac in phase 1, no clash with macOS (`[keys]` in `crates/screepy-core/src/config.rs`, `keys.rs`) |
| 14 | Fonts | Inter and JetBrains Mono (both SIL OFL 1.1) ship inside the application, with their licence texts; the system font and Menlo remain the fallback when registering them fails (`assets/fonts/`, `tools/fetch-fonts.sh`, `crates/screepy-mac/src/fonts.rs`) |
| 18 | Menu bar icon | Always visible, no setting to hide it: the app has no Dock icon, so it is the only entry point (`crates/screepy-mac/src/platform/status_item.rs`) |
| 13 | Audio tracks | One AAC track (48 kHz stereo, 128 kbit/s) as on Linux, asked for by the owner after the phase 3 test: with the microphone on, the system sound and the microphone are mixed (sum, then a limiter at 0.9, like `amix normalize=0` and `alimiter` upstream); the microphone alone is also written as stereo (`-ac 2` upstream); the system sound alone goes to the encoder as it arrives. The microphone is resampled to 48 kHz when its device runs at another rate. Verified on the Mac in phase 3B: one 2-channel track, the tone untouched by the limiter, muted seconds exactly silent, no gaps in 60 s (`crates/screepy-core/src/record/mix.rs`, `crates/screepy-mac/src/platform/writer.rs`) |
| - | Space or app switch while the overlay is open | A change of the active Space cancels the overlay (`NSWorkspaceActiveSpaceDidChangeNotification`), so no stale overlay stays behind. Switching apps alone does not close it (`crates/screepy-mac/src/platform/spaces.rs`) |
| - | Cursor over the overlay | While the overlay is open Screepy is the active application, so macOS applies its cursors (crosshair, resize arrows, hand, I-beam) through GPUI's cursor rects. The application that was in front is recorded before the activation and gets keyboard focus back on every close path (`yieldActivationToApplication` + `activateWithOptions`), unless the user switched to a third application meanwhile; after a Space change nothing is pulled back, Screepy only resigns. Hiding the system cursor and drawing one in the view is kept only as a fallback for when the activation does not take within 300 ms. The capture is taken before the activation, so the frozen frame still shows the front application as active. Side effects, none verified on a Mac yet: the menu bar is expected to keep showing the previous application's menus (an accessory application has none of its own); the previous application's windows look inactive under the overlay and for a moment after it closes; a Space change within 400 ms of opening is ignored in case the activation itself causes one (`crates/screepy-mac/src/focus.rs`, `Session::close` in `app.rs`, `platform/window.rs`) |

## Provisional

| # | Question | Assumption | Where it shows |
| --- | --- | --- | --- |
| 2 | Minimum macOS | 15 | `LSMinimumSystemVersion` in `bundle/Info.plist`, `depends_on macos: :sequoia` in the cask. CI builds on the `macos-15` runner, the oldest supported system |
| 6 | CLI and daemon model | Kept: one binary, `screepy daemon` plus thin clients over a Unix socket | `screepy_core::ipc` |
| 9 | Config location | `~/Library/Application Support/screepy/config.toml`; an absolute `$XDG_CONFIG_HOME` wins when set | `Config::dir` in `crates/screepy-core/src/config.rs` |
| - | Log location | `~/Library/Logs/screepy/screepy.log` | `files::log_dir` in `crates/screepy-core/src/files.rs` |
| 15 | Code sharing | Copy of the pure modules, pinned to an upstream commit in `UPSTREAM.md` | `crates/screepy-core`, `tools/upstream-diff.sh` |
| 16 | Name and bundle id | Screepy, `dev.screepy.Screepy` | `bundle/Info.plist`, `tools/sign.sh` |
| 19 | Licence | MIT, same holder as the Linux repository | `LICENSE` |
| 8 | Editor and pin shortcuts | Both Cmd and Ctrl are accepted until the owner decides | `Mods.command = platform \|\| control` in `crates/screepy-mac/src/ui/overlay.rs` and `ui/pin.rs` |
| 11 | OCR engine | Vision only for now; `ocr.engine = "tesseract"` or `"paddle"` logs a warning and uses Vision. A leading capital `I` gets its dot in Turkish lines by a vowel-harmony rule | `crates/screepy-core/src/ocr/vision.rs`, `Daemon::read_text` in `crates/screepy-mac/src/app.rs` |
| - | Architecture | (e) Rust core + GPUI + objc2 platform layer; falls back to (b) plain AppKit through objc2 if spike 2 fails | `crates/screepy-mac`, `crates/screepy-mac/examples/` |
| 12 | GIF encoder | Pure Rust only (`gif` crate, NeuQuant palette per changed rectangle), written frame by frame while recording; no ffmpeg path | `crates/screepy-core/src/record/gif.rs`, `GifSink` in `crates/screepy-mac/src/platform/stream.rs` |
| - | Sound and microphone switches | `a` and `m` in the capture bar count for the overlay they were pressed in; the next overlay starts from `video.audio` and `video.mic` again. On Linux the choice is carried to the next overlay; here a microphone switched on once stayed on although the configuration said off, which the phase 3 test on the Mac flagged as a privacy surprise. The delay (`t`) is still carried over | `Prefs::fresh` in `crates/screepy-core/src/overlay.rs`, `Daemon::show` in `crates/screepy-mac/src/app.rs` |
| - | Microphone capture | ScreenCaptureKit's own microphone output (`captureMicrophone`, macOS 15), no `AVCaptureSession`. Turning the microphone off during a recording leaves its part of the mix silent | `crates/screepy-mac/src/platform/stream.rs` |
| - | `video.quality` | Still the x264 CRF number of the Linux config, mapped to an average bit rate for VideoToolbox: 23 gives 0.04 bits per pixel and frame, 6 steps less double it, limits 0.4 to 60 Mbit/s. VideoToolbox passes the average freely on busy pictures (40 Mbit/s on noise for every quality on the Mac), so a hard limit of 1.5 times the average per second goes with it (`DataRateLimits`). Ordinary screen content stays far below both, so there the setting changes little. On the Mac (phase 3B) the limit is accepted but not applied: on noise 82 / 80 / 70 Mbit/s for quality 18 / 23 / 35, no frames dropped; a 0.5 s window and `RealTime` changed nothing. Ordinary content at 23 gives 0.28 Mbit/s | `record::bit_rate`, `record::rate_cap` in `crates/screepy-core/src/record/mod.rs`, `video_settings` in `crates/screepy-mac/src/platform/writer.rs` |
| - | Own windows in recordings | Indicator, spotlight, scrolling control and outline are left out of the stream by their window numbers; pins and the result card are recorded like any other window | `filter_without` in `crates/screepy-mac/src/platform/capture.rs` |
| - | Start at login | `SMAppService.mainApp` only (`screepy service enable\|disable\|status`, "Start at Login" in the menu); no LaunchAgent. Registering the main application is what the user does by adding it under Login Items: it needs no helper, no plist to write, keep in step and remove, the entry shows as "Screepy" in System Settings, and the launch goes through LaunchServices, so the daemon is the application the permissions belong to. A LaunchAgent that runs the binary directly loses that attribution, and one that runs `open` shows up as "open" in the list. `SMAppService` has no notarization requirement of its own. Verified on the Mac in phase 4 (macOS 26.7.3): `register` works for the ad hoc signed copy in `/Applications` and for the `Screepy Dev` signed bundle outside it, with no approval step; a copy that was never registered reports `notFound`, which `service status` shows as disabled. The daemon makes the call, not the command, since the registration belongs to the bundle of the calling process. If it turns out not to work ad hoc, a LaunchAgent written by `service enable` is the fallback | `crates/screepy-mac/src/platform/login.rs`, `Daemon::service` in `app.rs`, `crates/screepy-core/src/service.rs` |
| - | Daemon from another version | Every reply carries the daemon's version; a command that sees another one warns and names `screepy restart`, which stops the daemon, waits for its lock and starts the bundle the command belongs to. The command does not restart on its own: a recording may be running. The cask quits the daemon on upgrade and uninstall (`uninstall quit:`), so after `brew upgrade` the next command starts the new version | `ipc/client.rs` (`stale`, `restart`), `packaging/homebrew/Casks/screepy.rb` |
| - | Notification identifiers | Every notification has its own identifier (`screepy-<pid>-<serial>`), so a new one never replaces the previous one. Upstream replaces by a fixed id; on macOS it is not documented that a replaced request alerts again | `Daemon::notify` in `crates/screepy-mac/src/app.rs` |
| - | Bug report | `log --report` asks the daemon for the permission states, because a command run from a terminal would report the terminal's. Without a running daemon they are "unknown" and the report does not start one | `crates/screepy-core/src/report.rs`, `Daemon::facts` |
| - | Capture history shortcut | `keys.history` is `option+shift+h` by default, next to option+shift+1 and 2; macOS binds nothing to it, and cmd+H, cmd+option+H and cmd+shift+H are taken. It is not registered while `history.hours = 0` | `KEY_HISTORY` in `crates/screepy-core/src/config.rs`, `Daemon::apply_keys` |
| - | Capture history: restore | Restore reopens the result card and leaves the clipboard alone; the card's copy button copies. A capture that was only copied comes back from the history's private copy as an ordinary screenshot card, with copy, pin, show in folder and delete. Delete on a restored card deletes the file, as on a fresh one | `Store::result` in `crates/screepy-core/src/history/mod.rs`, `Daemon::history_act` in `crates/screepy-mac/src/app/history.rs` |
| - | Capture history: files | A saved capture is referenced by its path and never deleted by the history; a moved or deleted file leaves a dimmed card that can only be removed. At most 200 entries; the store only deletes files in its own folder whose names start with digits | `Store::drop_files`, `Store::sweep` |
| - | Capture history: panel window | A GPUI pop-up window with `WindowBackgroundAppearance::Blurred`, exactly as large as the panel; the platform masks GPUI's `NSVisualEffectView` to rounded corners and keeps the window shadow (`Host::frost`). Without a blur view the panel is drawn opaque. Written on Linux: the blur, the mask, the shadow and the fade are not yet verified on a Mac (`HISTORY-HANDOFF.md`) | `crates/screepy-mac/src/platform/window.rs`, `crates/screepy-mac/src/ui/history.rs` |
| - | Capture history: source application | The application in front when the capture started, not the owner of the captured window; its icon comes from `NSWorkspace` by bundle id. Not yet verified on a Mac | `Daemon::note_source`, `crates/screepy-mac/src/platform/icons.rs` |
| - | Quit during a recording | `quit` and `restart` finish the file and treat it like a stopped recording: the `saved` log line, the file on the clipboard and a notification that names it; no result card, because the daemon exits 0.6 s later. Upstream only interrupts ffmpeg and waits for it | `Daemon::shutdown_rec` in `crates/screepy-mac/src/app/record.rs`, `Daemon::quit` |

## Open

| # | Question |
| --- | --- |
| 8 | Editor shortcuts: Ctrl mapped to Cmd only, or both accepted? Both work for now (see Provisional). |
| 10 | Default folder for screenshots: `~/Pictures/Screenshots` as on Linux, or the Desktop as macOS does? (The copied code keeps the Linux behaviour for now.) |
| 11 | OCR engine: Vision by default with tesseract as an optional fallback? Default when Vision lacks Turkish? Keep PP-OCRv5 on macOS? Vision only for now (see Provisional). |
| 12 | GIF: pure Rust encoder only, or also an optional ffmpeg path? Pure Rust for now (see Provisional). |
| 15b | Later move to a shared `screepy-core` crate, which needs a refactor of the Linux repository? |

## Settled by the spikes

Results of the early experiments (`crates/screepy-mac/examples/spike*.rs`):

- GPUI stays (architecture (e)); the overlay window loses its Titled style bit and takes
  the screen frame through objc2 right after it opens.
- No Swift shim: ScreenCaptureKit, AVAssetWriter and Vision work through the objc2
  bindings.
- Captures run in the daemon inside `Screepy.app`; clients start it through LaunchServices.
  Development builds are signed with the fixed `Screepy Dev` identity.

Still open from the spikes: Mission Control,
covering the Dock, a second display with a different scale.
