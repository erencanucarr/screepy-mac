# Screepy for macOS

The macOS port of [screepy](https://github.com/erencanucarr/screepy), the screenshot,
recording, OCR and QR tool for Wayland: screenshots of an area, a window or a screen with an
annotation editor, video and GIF recording with sound, scrolling screenshots, text
recognition and QR codes, and a history of the last 24 hours of captures. One command line
tool with a daemon inside `Screepy.app`, a menu bar item and three global shortcuts.

Needs macOS 15 or newer on Apple Silicon. Licence: MIT.

Website: <https://erencanucarr.github.io/screepy-mac/>. The guide, with the shortcuts, the
commands and every setting: <https://erencanucarr.github.io/screepy-mac/docs/>

## Install

```sh
brew tap erencanucarr/tap
brew trust --tap erencanucarr/tap
brew install --cask erencanucarr/tap/screepy
```

Homebrew 6 and newer install from a tap outside the official ones only after it was
trusted; older versions do not know `brew trust` and do not need it.

The cask puts `Screepy.app` into `/Applications` and links the `screepy` command, its man
pages and the bash, zsh and fish completions. Homebrew is the only way Screepy is
distributed: there is no disk image and no update mechanism of its own.

```sh
screepy open              # start Screepy and open the capture overlay
screepy service enable    # start it at login
screepy setup             # shortcuts, and how to free ⌘⇧3, ⌘⇧4 and ⌘⇧5
```

### Permissions, and why macOS asks again after every update

On the first capture Screepy asks for the **Screen Recording** permission (System Settings >
Privacy & Security > Screen & System Audio Recording); the first recording with the
microphone asks for the **Microphone**.

Screepy is signed ad hoc and not notarized: there is no Apple Developer ID behind it. macOS
ties a permission to the signature of the application, and an ad hoc signature changes with
every build. **After every update macOS therefore asks for Screen Recording, and for the
microphone, again.** If the switch in System Settings is already on and captures still
fail, turn it off and on again, or remove the Screepy entry with the minus button and let
Screepy ask once more.

For the same reason the cask removes the quarantine attribute after installing; without that
Gatekeeper refuses to open an application that is not notarized.

## Use

| | |
| --- | --- |
| `option+shift+1` (⌥⇧1) | open the overlay: drag an area, click a window, or press Enter for the screen |
| `option+shift+2` (⌥⇧2) | capture the screen under the pointer |
| `option+shift+h` (⌥⇧H), `screepy history` | show or hide the capture history: every screenshot, recording and GIF of the last 24 hours, to restore, copy, open or drag out again. `history.position` in the config puts the panel at the `top`, `bottom`, `left` or `right` edge; the resize button in the panel lets you drag its edges to the size you want |
| `screepy record`, `gif`, `scroll`, `text`, `qr` | open the overlay for a video, a GIF, a scrolling screenshot, text recognition or a QR code |
| `screepy stop` | stop the recording |
| `screepy config` | open the settings file; saving it is enough |
| `screepy log --report` | a report to paste into a bug report, without your home directory and user name |
| `screepy restart` | after an update: replace the daemon that is still running from the old version |

Everything is also in the menu bar item. `screepy --help` and `man screepy` list the rest.
The shortcuts are set under `[keys]` in
`~/Library/Application Support/screepy/config.toml`; the log is
`~/Library/Logs/screepy/screepy.log`.

## Update and remove

```sh
brew upgrade --cask screepy
brew uninstall --cask screepy          # keeps settings and log
brew uninstall --zap --cask screepy    # removes them too
```

## Build from source

On a Mac with Apple Silicon and macOS 15 or newer. You need
[rustup](https://rustup.rs) (it installs the Rust version named in `rust-toolchain.toml`) and
Xcode with its Metal Toolchain, which GPUI uses to compile its shaders; `xcode-select -p`
has to name Xcode, not the Command Line Tools:

```sh
xcodebuild -downloadComponent MetalToolchain    # once, on Xcode 26 or newer
git clone https://github.com/erencanucarr/screepy-mac
cd screepy-mac
tools/bundle.sh && tools/sign.sh                # builds and signs dist/Screepy.app
dist/Screepy.app/Contents/MacOS/screepy open    # starts it and opens the overlay
```

`tools/sign.sh` signs ad hoc, so macOS asks for the Screen Recording permission again after
every rebuild. To keep it, create a self-signed code signing certificate once and name it in
`SCREEPY_SIGN_IDENTITY`; the head of `tools/sign.sh` says how.

## Development

```sh
nix develop -c cargo test --workspace --no-default-features   # on Linux: the core
cargo test                                                    # on macOS
tools/release.sh                                              # the release archive and the cask
```

- [CHANGELOG.md](CHANGELOG.md): what each version brought
- [DECISIONS.md](DECISIONS.md): what is decided, assumed and still open
- [ARCHITECTURE.md](ARCHITECTURE.md): layout, coordinate systems, permission model
- [UPSTREAM.md](UPSTREAM.md): which files come from the Linux repository and what changed
- [packaging/homebrew](packaging/homebrew): the cask and the README of the tap
