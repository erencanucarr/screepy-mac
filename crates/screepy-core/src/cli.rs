use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use clap::{CommandFactory, Parser, Subcommand, ValueEnum};
use clap_complete::Shell;

use crate::config::Config;
use crate::ipc::{self, Invocation};

const ABOUT: &str = "Screenshot tool for macOS";

const LONG_ABOUT: &str = "Screenshot tool for macOS, a port of screepy for Wayland.

The daemon lives in Screepy.app. It owns the menu bar item, the global shortcuts, the overlay \
and every capture, so macOS asks for the Screen Recording permission once, for Screepy. Every \
other command talks to it over a Unix socket. `open` and `screen` start the daemon through \
LaunchServices when it is not running; the others fail with exit status 1 instead.

Overlay keys: drag selects an area, Space switches to window selection, Tab and Shift+Tab \
cycle area/window/screen, Cmd+A selects every display, t cycles the delay (0, 3, 10 s by \
default), Enter captures, Esc cancels. After a selection, drag its handles to adjust it and \
press Enter to save and copy.";

#[derive(Debug, Parser)]
#[command(
    name = "screepy",
    version,
    about = ABOUT,
    long_about = LONG_ABOUT,
    after_help = "Shortcuts are set under [keys] in the config; `screepy config` opens it.",
    after_long_help = after_long_help(),
    arg_required_else_help = true
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Cmd,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum ModeArg {
    Region,
    Window,
    Screen,
}

impl ModeArg {
    fn word(self) -> &'static str {
        match self {
            ModeArg::Region => "region",
            ModeArg::Window => "window",
            ModeArg::Screen => "screen",
        }
    }
}

const MODE_HELP: &str = "Start in this selection mode";

fn with_mode(cmd: &str, mode: Option<ModeArg>) -> Vec<String> {
    let mut out = vec![cmd.to_owned()];
    if let Some(m) = mode {
        out.extend(["--mode".to_owned(), m.word().to_owned()]);
    }
    out
}

#[derive(Debug, Subcommand)]
pub enum Cmd {
    #[command(
        about = "Run the daemon (the capture commands start it on demand)",
        long_about = "Run the daemon in the foreground. It listens on screepy.sock in the \
user's temporary directory. Started from a terminal it borrows the terminal's Screen \
Recording permission; the capture commands start Screepy.app through LaunchServices instead, \
so the permission belongs to Screepy. Exits with status 1 when a daemon already runs."
    )]
    Daemon,
    #[command(about = "Open the capture overlay for a screenshot of an area, window or screen")]
    Open {
        #[arg(long, value_enum, help = MODE_HELP)]
        mode: Option<ModeArg>,
    },
    #[command(about = "Save and copy the screen under the pointer without the overlay")]
    Screen {
        #[arg(
            long,
            help = "Capture every display in one image, scaled to the sharpest one"
        )]
        all: bool,
    },
    #[command(about = "Open the overlay for a scrolling (long) screenshot")]
    Scroll {
        #[arg(long, value_enum, help = MODE_HELP)]
        mode: Option<ModeArg>,
    },
    #[command(
        about = "Open the overlay for a video recording; stops a running recording",
        long_about = "Open the overlay for a video recording (MP4, H.264). While a recording \
runs, this command, `open`, `gif` and `stop` end it and save the file."
    )]
    Record {
        #[arg(long, value_enum, help = MODE_HELP)]
        mode: Option<ModeArg>,
    },
    #[command(about = "Open the overlay for a GIF recording; stops a running recording")]
    Gif {
        #[arg(long, value_enum, help = MODE_HELP)]
        mode: Option<ModeArg>,
    },
    #[command(about = "Open the overlay to read the text in an area and copy it")]
    Text {
        #[arg(long, value_enum, help = MODE_HELP)]
        mode: Option<ModeArg>,
    },
    #[command(about = "Open the overlay to read a QR code and copy its content")]
    Qr {
        #[arg(long, value_enum, help = MODE_HELP)]
        mode: Option<ModeArg>,
    },
    #[command(about = "Finish the running recording or scrolling capture")]
    Stop,
    #[command(about = "Cancel the overlay, a countdown or the running scrolling capture")]
    Cancel,
    #[command(about = "Confirm the current selection, like pressing Enter in the overlay")]
    Capture,
    #[command(about = "Switch the open overlay to area, window or screen selection")]
    Mode {
        #[arg(value_enum)]
        mode: ModeArg,
    },
    #[command(about = "Pin an image (PNG, JPEG, WebP or GIF) on the screen")]
    Pin { file: std::path::PathBuf },
    #[command(
        about = "Capture one window, even a covered one, without the overlay",
        long_about = "Capture one window, even a covered one, without the overlay. --list prints \
the open windows as id, application (bundle id) and title, separated by tabs. Without -o the \
image goes to the screenshot folder and its path is printed; `-o -` writes a PNG to standard \
output."
    )]
    Window {
        #[arg(long, help = "List the open windows")]
        list: bool,
        #[arg(long, help = "Bundle id of the application, exact")]
        app_id: Option<String>,
        #[arg(long, help = "Part of the window title")]
        title: Option<String>,
        #[arg(long, help = "Window id from --list")]
        id: Option<String>,
        #[arg(short, long, help = "File to write, or - for standard output")]
        output: Option<std::path::PathBuf>,
        #[arg(long, help = "Copy the image to the clipboard too")]
        copy: bool,
    },
    #[command(about = "Close every pinned image")]
    UnpinAll,
    #[command(
        about = "Show or hide the capture history",
        long_about = "Show the capture history on the screen under the pointer, or hide it when \
it is open: the screenshots, scrolling captures, recordings and GIFs of the last day \
(`history.hours` in the config, 24 by default; 0 turns the history off). `history.position` \
puts the panel at the top, bottom, left or right edge of the screen. Return puts the selected capture \
back as its result card, Delete removes it from the history, Esc closes the panel. Saved \
files are never deleted by the history."
    )]
    History,
    #[command(about = "Put back what the clipboard held before the last saved screenshot")]
    RestoreClipboard,
    #[command(
        about = "Reload the configuration file",
        long_about = "Reload the configuration file. The daemon also reloads it by itself when \
the file changes; on errors the previous settings stay active and the error is printed."
    )]
    Reload,
    #[command(
        about = "Open the configuration file in a text editor, or check it",
        long_about = "Without a subcommand, open the configuration file in the default text \
editor. A file that does not exist yet starts as a template that lists every setting with its \
default, commented out. Saving is enough: the running daemon reloads the file. Needs no daemon."
    )]
    Config {
        #[command(subcommand)]
        action: Option<ConfigCmd>,
    },
    #[command(about = "Check that the daemon is running (exit status 1 when it is not)")]
    Ping,
    #[command(about = "Stop the daemon")]
    Quit,
    #[command(
        about = "Stop the daemon and start the one of this version",
        long_about = "Stop the running daemon and start Screepy.app again, the copy this \
command belongs to. Use it after an update when a command warns that the running daemon is \
from another version. A recording in progress is finished and saved first."
    )]
    Restart,
    #[command(
        about = "Print the shortcuts and how to bind the other commands to keys",
        long_about = "Print the global shortcuts Screepy registers, how to turn off the macOS \
screenshot shortcuts (cmd+shift+3, 4, 5) so that Screepy can use them, and examples for skhd, \
Raycast and the Shortcuts app that put the other commands on keys. Needs no daemon."
    )]
    Setup,
    #[command(
        about = "Start Screepy at login, or stop doing so",
        long_about = "Optional: without it the daemon starts on the first capture. `enable` \
registers Screepy.app as a login item (SMAppService), `disable` removes it, `status` shows \
what macOS has on record. The request is carried out by the daemon inside Screepy.app, so \
all three start it when it is not running. macOS lists the entry under System Settings > \
General > Login Items & Extensions, where it can be turned off too."
    )]
    Service {
        #[arg(value_enum)]
        step: crate::service::Step,
    },
    #[command(
        about = "Show screepy's log, or a report to paste into a bug report",
        long_about = "Print the last lines of screepy's log, ~/Library/Logs/screepy/screepy.log. \
The daemon and failing commands append their errors and warnings with a time stamp; at about \
1 MB the file moves to screepy.log.1. The log holds error messages and paths, never clipboard \
contents. `--report` prints a Markdown code block for a GitHub issue: version, install method, \
macOS version, hardware model, displays and their scales, the Screen Recording, microphone \
and notification permissions, start at login, helper tools, the daemon's version and the \
last log lines, with your home directory and user name removed. The permissions are the \
daemon's, so they read \"unknown\" while it is not running. Needs no daemon otherwise."
    )]
    Log {
        #[arg(
            short = 'n',
            long = "lines",
            value_name = "N",
            default_value_t = crate::log::DEFAULT_LINES,
            help = "How many of the last lines to print"
        )]
        lines: usize,
        #[arg(short, long, help = "Keep printing lines as they are written")]
        follow: bool,
        #[arg(
            long,
            conflicts_with_all = ["follow", "report"],
            help = "Print the path of the log file"
        )]
        path: bool,
        #[arg(
            long,
            conflicts_with = "follow",
            help = "Print a report to paste into a GitHub issue"
        )]
        report: bool,
    },
    #[command(about = "Print a shell completion script to standard output")]
    Completions {
        #[arg(value_enum)]
        shell: Shell,
    },
    #[command(
        hide = true,
        about = "Write man pages into a directory, or print screepy(1) to standard output"
    )]
    Manpage {
        #[arg(value_hint = clap::ValueHint::DirPath)]
        dir: Option<PathBuf>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Subcommand)]
pub enum ConfigCmd {
    #[command(about = "Open the configuration file in the default text editor (the default)")]
    Edit,
    #[command(
        about = "Check the configuration file",
        long_about = "Check the configuration file and print what is wrong with it, with line \
numbers: syntax errors, wrong types, unknown keys, numbers outside their range and values \
screepy would skip. Exits with status 1 when the file has errors the daemon would reject; \
warnings alone exit with 0."
    )]
    Check,
    #[command(about = "Print the path of the configuration file")]
    Path,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigRequest {
    Edit,
    Check,
    Path,
}

pub enum Action {
    Run(Invocation),
    Log(crate::log::Request),
    Config(ConfigRequest),
    Setup,
    Restart,
    Completions(Shell),
    Manpage(Option<PathBuf>),
}

fn shortcuts() -> String {
    let keys = Config::default().keys;
    format!(
        "  The daemon registers global shortcuts from the [keys] section of the config:
  keys.open    (default {open})   opens the overlay
  keys.screen  (default {screen})   captures the screen under the pointer
  keys.history (default {history})   shows or hides the capture history
  macOS keeps cmd+shift+3, 4 and 5 for itself unless they are turned off in
  System Settings > Keyboard > Keyboard Shortcuts > Screenshots.
  `screepy setup` prints the steps and examples for the other commands.",
        open = keys.open,
        screen = keys.screen,
        history = keys.history,
    )
}

const ENVIRONMENT: &str =
    "  SCREEPY_APPEARANCE   light or dark; overrides the appearance setting and the system
  LC_ALL, LC_MESSAGES  interface language (en, tr); unset, the system language is used
  LANG                 interface language when the system names none
  XDG_CONFIG_HOME      when absolute, the config is read from $XDG_CONFIG_HOME/screepy
  VISUAL, EDITOR       editor for `screepy config`; unset, the default text editor opens";

const FILES: &str = "  ~/Library/Application Support/screepy/config.toml   configuration
  ~/Library/Logs/screepy/screepy.log                  log
  $(getconf DARWIN_USER_TEMP_DIR)screepy-<uid>/screepy.sock
                                                      daemon socket";

fn after_long_help() -> String {
    format!(
        "SHORTCUTS:\n{}\n\nENVIRONMENT:\n{ENVIRONMENT}\n\nFILES:\n{FILES}",
        shortcuts()
    )
}

pub fn command() -> clap::Command {
    Cli::command()
}

fn words(cmd: &Cmd) -> Vec<String> {
    let one = |w: &str| vec![w.to_owned()];
    match cmd {
        Cmd::Daemon => one("daemon"),
        Cmd::Open { mode } => with_mode("open", *mode),
        Cmd::Scroll { mode } => with_mode("scroll", *mode),
        Cmd::Record { mode } => with_mode("record", *mode),
        Cmd::Gif { mode } => with_mode("gif", *mode),
        Cmd::Text { mode } => with_mode("text", *mode),
        Cmd::Qr { mode } => with_mode("qr", *mode),
        Cmd::Screen { all: false } => one("screen"),
        Cmd::Screen { all: true } => vec!["screen".to_owned(), "--all".to_owned()],
        Cmd::Stop => one("stop"),
        Cmd::Cancel => one("cancel"),
        Cmd::Capture => one("capture"),
        Cmd::Mode { mode } => vec!["mode".to_owned(), mode.word().to_owned()],
        Cmd::Pin { file } => {
            let file = std::path::absolute(file).unwrap_or_else(|_| file.clone());
            vec!["pin".to_owned(), file.to_string_lossy().into_owned()]
        }
        Cmd::UnpinAll => one("unpin-all"),
        Cmd::History => one("history"),
        Cmd::Window {
            list,
            app_id,
            title,
            id,
            output,
            copy,
        } => {
            let mut out = one("window");
            if *list {
                out.push("--list".into());
            }
            for (flag, value) in [("--app-id", app_id), ("--title", title), ("--id", id)] {
                if let Some(value) = value {
                    out.push(flag.into());
                    out.push(value.clone());
                }
            }
            if let Some(path) = output {
                let path = if path.as_os_str() == "-" {
                    path.clone()
                } else {
                    std::path::absolute(path).unwrap_or_else(|_| path.clone())
                };
                out.push("--output".into());
                out.push(path.to_string_lossy().into_owned());
            }
            if *copy {
                out.push("--copy".into());
            }
            out
        }
        Cmd::RestoreClipboard => one("restore-clipboard"),
        Cmd::Reload => one("reload"),
        Cmd::Ping => one("ping"),
        Cmd::Quit => one("quit"),
        Cmd::Config { .. }
        | Cmd::Log { .. }
        | Cmd::Setup
        | Cmd::Restart
        | Cmd::Service { .. }
        | Cmd::Completions { .. }
        | Cmd::Manpage { .. } => Vec::new(),
    }
}

pub fn action(cli: &Cli) -> Result<Action, String> {
    match &cli.command {
        Cmd::Config { action } => Ok(Action::Config(match action {
            None | Some(ConfigCmd::Edit) => ConfigRequest::Edit,
            Some(ConfigCmd::Check) => ConfigRequest::Check,
            Some(ConfigCmd::Path) => ConfigRequest::Path,
        })),
        Cmd::Log {
            lines,
            follow,
            path,
            report,
        } => Ok(Action::Log(match (path, report) {
            (true, _) => crate::log::Request::Path,
            (_, true) => crate::log::Request::Report,
            _ => crate::log::Request::Show {
                lines: *lines,
                follow: *follow,
            },
        })),
        Cmd::Setup => Ok(Action::Setup),
        Cmd::Restart => Ok(Action::Restart),
        Cmd::Service { step } => Ok(Action::Run(Invocation::Send(ipc::Command::Service {
            step: *step,
        }))),
        Cmd::Completions { shell } => Ok(Action::Completions(*shell)),
        Cmd::Manpage { dir } => Ok(Action::Manpage(dir.clone())),
        cmd => ipc::parse_args(&words(cmd)).map(Action::Run),
    }
}

fn roff_block(title: &str, body: &str) -> String {
    let mut out = format!(".SH {title}\n.nf\n");
    for line in body.lines() {
        let line = line.strip_prefix("  ").unwrap_or(line);
        let escaped = line.replace('\\', "\\e").replace('-', "\\-");
        if escaped.starts_with(['.', '\'']) {
            out.push_str("\\&");
        }
        out.push_str(&escaped);
        out.push('\n');
    }
    out.push_str(".fi\n");
    out
}

pub fn render_man(out: &mut dyn Write) -> std::io::Result<()> {
    let man = clap_mangen::Man::new(command().after_long_help(None::<&str>));
    man.render_title(out)?;
    man.render_name_section(out)?;
    man.render_synopsis_section(out)?;
    man.render_description_section(out)?;
    man.render_options_section(out)?;
    man.render_subcommands_section(out)?;
    out.write_all(roff_block("SHORTCUTS", &shortcuts()).as_bytes())?;
    out.write_all(roff_block("ENVIRONMENT", ENVIRONMENT).as_bytes())?;
    out.write_all(roff_block("FILES", FILES).as_bytes())?;
    man.render_version_section(out)
}

pub fn completions(shell: Shell, out: &mut dyn Write) {
    clap_complete::generate(shell, &mut command(), "screepy", out);
}

pub fn manpages(dir: Option<&Path>) -> Result<()> {
    let Some(dir) = dir else {
        return render_man(&mut std::io::stdout().lock()).context("cannot write the man page");
    };
    let fail = || format!("cannot write man pages to {}", dir.display());
    std::fs::create_dir_all(dir).with_context(fail)?;
    clap_mangen::generate_to(command().after_long_help(None::<&str>), dir).with_context(fail)?;
    let mut page = Vec::new();
    render_man(&mut page).with_context(fail)?;
    std::fs::write(dir.join("screepy.1"), page).with_context(fail)
}

pub fn man_pages() -> Vec<String> {
    fn walk(cmd: &clap::Command, name: &str, out: &mut Vec<String>) {
        out.push(format!("{name}.1"));
        for sub in cmd.get_subcommands().filter(|s| !s.is_hide_set()) {
            walk(sub, &format!("{name}-{}", sub.get_name()), out);
        }
    }
    let mut out = Vec::new();
    walk(&command(), "screepy", &mut out);
    out
}

pub const BUNDLE_ID: &str = "dev.screepy.Screepy";

pub fn launched_as_app(args: &[String], bundle_env: Option<&str>, by_launchd: bool) -> bool {
    args.is_empty() && (bundle_env == Some(BUNDLE_ID) || by_launchd)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::Command;
    use crate::shot::{Kind, Mode};

    fn run(line: &str) -> Result<Action, String> {
        let cli = Cli::try_parse_from(line.split_whitespace()).map_err(|e| e.to_string())?;
        action(&cli)
    }

    fn sent(line: &str) -> Command {
        match run(line) {
            Ok(Action::Run(Invocation::Send(cmd))) => cmd,
            _ => panic!("{line} does not send a command"),
        }
    }

    #[test]
    fn the_command_definition_is_consistent() {
        command().debug_assert();
    }

    #[test]
    fn capture_commands_map_to_the_wire_format() {
        assert_eq!(
            sent("screepy open"),
            Command::Open {
                kind: Kind::Photo,
                mode: None
            }
        );
        assert_eq!(
            sent("screepy open --mode window"),
            Command::Open {
                kind: Kind::Photo,
                mode: Some(Mode::Window)
            }
        );
        assert_eq!(sent("screepy screen"), Command::Screen);
        assert_eq!(sent("screepy screen --all"), Command::ScreenAll);
        assert_eq!(sent("screepy capture"), Command::Capture);
        assert_eq!(sent("screepy cancel"), Command::Cancel);
        assert_eq!(
            sent("screepy mode screen"),
            Command::Mode { mode: Mode::Screen }
        );
        assert_eq!(sent("screepy reload"), Command::Reload);
        assert_eq!(sent("screepy ping"), Command::Ping);
        assert_eq!(sent("screepy quit"), Command::Quit);
        assert_eq!(sent("screepy history"), Command::History);
        assert!(Command::History.starts_daemon());
        assert_eq!(Command::History.word(), "history");
        assert!(run("screepy history now").is_err());
        assert!(matches!(
            run("screepy daemon"),
            Ok(Action::Run(Invocation::Daemon))
        ));
        assert!(run("screepy open --mode sideways").is_err());
        assert!(run("screepy mode").is_err());
        assert!(run("screepy dance").is_err());
    }

    #[test]
    fn every_command_is_in_the_help() {
        assert_eq!(
            sent("screepy gif --mode screen"),
            Command::Open {
                kind: Kind::Gif,
                mode: Some(Mode::Screen)
            }
        );
        assert_eq!(sent("screepy stop"), Command::Stop);
        assert_eq!(sent("screepy unpin-all"), Command::UnpinAll);
        let help = command().render_long_help().to_string();
        for shown in [
            "record",
            "gif",
            "scroll",
            "stop",
            "open",
            "screen",
            "capture",
            "cancel",
            "mode",
            "reload",
            "ping",
            "quit",
            "pin",
            "unpin-all",
            "restore-clipboard",
            "history",
            "restart",
            "setup",
            "service",
            "completions",
            "log",
            "config",
        ] {
            assert!(
                help.lines()
                    .any(|l| l.trim_start().starts_with(&format!("{shown} "))),
                "{shown} is missing"
            );
        }
        assert!(help.contains("ENVIRONMENT:") && help.contains("FILES:"));
        assert!(help.contains("option+shift+1"));
        assert!(!help.contains("XDG_RUNTIME_DIR") && !help.contains("Wayland compositors"));
    }

    #[test]
    fn config_and_log_need_no_daemon() {
        assert!(matches!(
            run("screepy config"),
            Ok(Action::Config(ConfigRequest::Edit))
        ));
        assert!(matches!(
            run("screepy config check"),
            Ok(Action::Config(ConfigRequest::Check))
        ));
        assert!(matches!(
            run("screepy config path"),
            Ok(Action::Config(ConfigRequest::Path))
        ));
        assert!(matches!(
            run("screepy log -n 5"),
            Ok(Action::Log(crate::log::Request::Show {
                lines: 5,
                follow: false
            }))
        ));
        assert!(matches!(
            run("screepy log --path"),
            Ok(Action::Log(crate::log::Request::Path))
        ));
        assert!(run("screepy log --path --follow").is_err());
        assert!(matches!(
            run("screepy log --report"),
            Ok(Action::Log(crate::log::Request::Report))
        ));
        assert!(run("screepy log --report --follow").is_err());
        assert!(run("screepy log --path --report").is_err());
        assert!(matches!(run("screepy setup"), Ok(Action::Setup)));
        assert!(matches!(run("screepy restart"), Ok(Action::Restart)));
        assert!(matches!(
            run("screepy completions zsh"),
            Ok(Action::Completions(Shell::Zsh))
        ));
        assert!(matches!(run("screepy manpage"), Ok(Action::Manpage(None))));
    }

    #[test]
    fn service_steps_go_to_the_daemon_and_start_it() {
        use crate::service::Step;
        for (word, step) in [
            ("enable", Step::Enable),
            ("disable", Step::Disable),
            ("status", Step::Status),
        ] {
            let cmd = sent(&format!("screepy service {word}"));
            assert_eq!(cmd, Command::Service { step });
            assert!(cmd.starts_daemon());
            assert_eq!(cmd.word(), "service");
        }
        assert!(run("screepy service").is_err());
        assert!(run("screepy service restart").is_err());
        assert!(!Command::Facts.starts_daemon());
    }

    #[test]
    fn the_man_page_carries_the_extra_sections_once() {
        let mut page = Vec::new();
        render_man(&mut page).unwrap();
        let page = String::from_utf8_lossy(&page);
        for section in ["SHORTCUTS", "ENVIRONMENT", "FILES"] {
            assert_eq!(page.matches(&format!(".SH {section}\n")).count(), 1);
        }
        assert!(page.contains("option+shift+1"));
        assert!(page.contains("screepy\\-service(1)"));
        assert!(page.contains("screepy\\-setup(1)"));
        assert!(!page.contains("screepy\\-manpage(1)"));
        assert!(page.contains("~/Library/Logs/screepy/screepy.log"));
    }

    #[test]
    fn man_pages_are_written_for_every_visible_command() {
        let dir = std::env::temp_dir().join(format!("screepy-man-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        manpages(Some(&dir)).unwrap();
        let mut written: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        written.sort();
        let mut expected = man_pages();
        expected.sort();
        assert_eq!(written, expected);
        assert!(expected.contains(&"screepy-config-check.1".to_owned()));
        assert!(!expected.iter().any(|p| p.contains("manpage")));
        let main = std::fs::read_to_string(dir.join("screepy.1")).unwrap();
        assert!(main.contains(".SH FILES"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_cask_links_every_man_page_and_completion() {
        let cask = include_str!("../../../packaging/homebrew/Casks/screepy.rb");
        let mut linked: Vec<&str> = cask
            .lines()
            .filter_map(|l| l.trim().strip_prefix("manpage \""))
            .filter_map(|l| l.strip_suffix('"'))
            .filter_map(|l| l.rsplit_once("/man/man1/"))
            .map(|(_, page)| page)
            .collect();
        linked.sort_unstable();
        let mut expected = man_pages();
        expected.sort();
        assert_eq!(linked, expected);
        for file in ["screepy.bash", "screepy.fish", "_screepy"] {
            assert!(cask.contains(&format!("/Resources/completions/{file}\"")));
        }
        assert!(cask.contains(&format!("uninstall quit: \"{BUNDLE_ID}\"")));
        assert!(cask.contains(concat!("  version \"", env!("CARGO_PKG_VERSION"), "\"\n")));
    }

    #[test]
    fn completions_know_the_commands() {
        for shell in [Shell::Bash, Shell::Zsh, Shell::Fish] {
            let mut out = Vec::new();
            completions(shell, &mut out);
            let script = String::from_utf8_lossy(&out);
            assert!(script.contains("restore-clipboard"), "{shell}");
            assert!(script.contains("history"), "{shell}");
            assert!(script.contains("service"), "{shell}");
        }
    }

    #[test]
    fn window_requests_carry_their_filters_and_an_absolute_target() {
        use crate::window::{Output, Query, Request};
        assert_eq!(
            sent("screepy window --list"),
            Command::Window {
                request: Request::List
            }
        );
        let Command::Window {
            request:
                Request::Capture {
                    query,
                    output,
                    copy,
                },
        } = sent("screepy window --app-id com.apple.Safari --title docs -o shot.png --copy")
        else {
            panic!("expected a capture request");
        };
        assert_eq!(
            query,
            Query {
                app_id: Some("com.apple.Safari".into()),
                title: Some("docs".into()),
                id: None
            }
        );
        assert!(copy);
        let Output::File(path) = output else {
            panic!("expected a file");
        };
        assert!(path.is_absolute() && path.ends_with("shot.png"));
        let Command::Window {
            request: Request::Capture { output, .. },
        } = sent("screepy window --id 42 -o -")
        else {
            panic!("expected a capture request");
        };
        assert_eq!(output, Output::Stdout);
        assert!(run("screepy window").is_err());
    }

    #[test]
    fn a_bare_launch_from_launch_services_is_the_daemon() {
        let none: [String; 0] = [];
        assert!(launched_as_app(&none, Some(BUNDLE_ID), false));
        assert!(launched_as_app(&none, None, true));
        assert!(!launched_as_app(&["open".to_owned()], None, true));
        assert!(!launched_as_app(&none, Some("com.apple.Terminal"), false));
        assert!(!launched_as_app(&none, None, false));
        assert!(!launched_as_app(
            &["open".to_owned()],
            Some(BUNDLE_ID),
            false
        ));
    }
}
