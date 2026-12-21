# Changelog

Versions of the macOS port. They are independent of the Linux versions; `UPSTREAM.md` names
the Linux commit the core was ported from.

## 0.1.2 - 2026-12-21

### Added

- A capture history: every screenshot, scrolling capture, video and GIF that was saved or
  copied is kept for 24 hours and shown in a panel along the top of the screen, with a
  thumbnail, its age, its size and the application that was in front. Open it with
  option+shift+H, `screepy history` or Capture History in the menu bar item. Restore brings
  a capture's result card back, so copy, pin, drag and delete work as right after the
  capture; a capture can also be copied, opened, shown in Finder or removed from the panel,
  with the keyboard (arrows, Return, Space, cmd+C, cmd+R, Delete, cmd+1 to 4 for the
  filters), a right-click menu or the buttons on a card.
- `history.hours`, how long a capture stays in the history (default 24, at most 720); 0
  turns the history off and empties it. Captures that were only copied are kept as a private
  copy under `~/Library/Application Support/screepy/history` for that time; a saved file is
  never deleted by the history.
- `history.position`, the screen edge the history opens on: `"top"` (the default) or
  `"bottom"` for a strip of cards, `"left"` or `"right"` for a column that is walked with
  the up and down arrows. The panel stays clear of the menu bar and the Dock.
- The history panel can be resized: the resize button in its header (or Resize Panel under
  the ••• button) turns on an edit mode in which the edges away from the screen edge are
  dragged like those of a window. The cards grow and shrink with the height of a strip or
  the width of a column. Done, Return or Esc leaves the mode, Reset returns to the default
  size. The size is remembered separately for the strip and the column, in `panel.json`
  beside the history, and is cut to the display the panel opens on.
- `keys.history`, the global shortcut of the history, option+shift+H by default.

## 0.1.1 - 2026-12-18

### Added

- A Keyboard Shortcuts window, in the menu bar item and once at the first start: it shows
  whether macOS still answers cmd+shift+3, 4 and 5, opens Keyboard settings, notices when
  they are turned off, and then gives them to Screepy (screen, area or window, and video
  recording) in `[keys]`, keeping the file's comments.
- `keys.record`, a global shortcut for the video recording overlay; not set by default.
- A notification when a shortcut in `[keys]` is one macOS still answers.

### Fixed

- Screepy follows the macOS interface language. A Mac in English with the region set to
  Turkey showed Screepy in Turkish, because macOS sets `LANG` from the region; `LANG` is now
  used only when the system names no language, and `LC_ALL` or `LC_MESSAGES` still override it.

## 0.1.0 - 2026-12-16

The first release: screepy for macOS 15 or newer on Apple Silicon, installed with Homebrew.
Ported from screepy 0.1.15 for Wayland (`34d07f6`).

### Capturing

- Screenshots of an area, a window or a screen from a frozen overlay, with a loupe, a delay
  and selection across displays; `screen` and `screen --all` without the overlay.
- Annotation editor: pen, highlighter, line, arrow, rectangle, ellipse, numbered steps, text,
  blur and redact, with undo and a colour picker.
- Video (MP4, H.264) and GIF recording of an area, a window or a screen, with system sound
  and the microphone mixed into one track, a highlight around the recorded area and a
  countdown.
- Scrolling screenshots stitched while you scroll.
- Text recognition and QR codes with the Vision framework.
- Result card with drag and drop, pinned images that float above other windows, and a
  clipboard that can be put back.
- `window` captures one window, even a covered one, for scripts.
- A recording that is still running when Screepy quits or restarts is finished, copied to the
  clipboard and announced by a notification.

### Application

- A menu bar item with every capture kind, the pinned images, the settings file, the log,
  start at login and the version.
- Global shortcuts: `option+shift+1` opens the overlay, `option+shift+2` captures the
  screen; both can be changed under `[keys]`.
- English and Turkish interface, light and dark appearance, the Linux theme settings.

### Command line

- The Linux commands, with the daemon inside `Screepy.app`: `open`, `screen`, `scroll`,
  `record`, `gif`, `text`, `qr`, `stop`, `cancel`, `capture`, `mode`, `pin`, `unpin-all`,
  `restore-clipboard`, `window`, `reload`, `ping`, `quit`.
- `service enable|disable|status` starts Screepy at login.
- `setup` prints the shortcuts, how to free the macOS screenshot shortcuts and examples for
  skhd, Raycast and the Shortcuts app.
- `log --report` prints a report for a bug report, without the home directory and user
  name.
- `config`, `config check` and `config path`; `config` uses `$VISUAL` or `$EDITOR` when set.
- `restart` replaces a daemon left running from another version.
- Completions for bash, zsh and fish, and man pages.

### Known limits

- Screepy is signed ad hoc and not notarized. macOS asks for the Screen Recording and
  Microphone permissions again after every update.
- `video.quality` has little effect: VideoToolbox does not hold the bit rate it is given on
  very busy pictures. Ordinary screen content stays small at every setting.
- Text recognition uses Vision only; `ocr.engine = "tesseract"` and `"paddle"` fall back to
  it.
- During a recording the menu bar item can hide behind the notch on a crowded menu bar.
