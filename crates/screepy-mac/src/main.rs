use std::process::ExitCode;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use clap::Parser;
use screepy_core::cli::{self, Action, Cli, ConfigRequest};
use screepy_core::config::{Config, file};
use screepy_core::ipc::{self, Invocation};
use screepy_core::{files, hint, i18n, log, report, service, setup};
use screepy_mac::platform::host::{Host, Sys};
use screepy_mac::platform::launch;

const QUICK_EDIT: Duration = Duration::from_secs(1);

fn prepare() {
    if let Some(root) = Sys::temp_root() {
        files::set_temp_root(root);
    }
    let system = Sys::languages().into_iter().next().unwrap_or_default();
    i18n::init(&system);
}

#[cfg(feature = "ui")]
fn daemon() -> ExitCode {
    log::init("daemon");
    if let Err(e) = files::ensure_runtime_dir() {
        screepy_core::log_error!("{e:#}");
        return ExitCode::FAILURE;
    }
    screepy_mac::app::run()
}

#[cfg(not(feature = "ui"))]
fn daemon() -> ExitCode {
    eprintln!("screepy: this build has no interface; build with the `ui` feature");
    ExitCode::FAILURE
}

fn edit(path: &std::path::Path) -> Result<bool> {
    let t = i18n::t();
    file::ensure(path, t.pictures_dir, t.videos_dir)?;
    let visual = std::env::var("VISUAL").ok();
    let editor = std::env::var("EDITOR").ok();
    let Some(editor) = file::editor(visual.as_deref(), editor.as_deref()) else {
        launch::open_text(path)?;
        return Ok(true);
    };
    let started = Instant::now();
    let status = file::editor_command(&editor, path)
        .status()
        .with_context(|| format!("cannot run {editor}"))?;
    if !status.success() {
        bail!("{editor} ended with {status}");
    }
    if started.elapsed() < QUICK_EDIT {
        eprintln!("{}", file::RETURNED_AT_ONCE);
    }
    let (found, ok) = file::check_file(path)?;
    print!("{found}");
    Ok(ok)
}

fn config(request: ConfigRequest) -> ExitCode {
    let path = Config::path();
    let done = match request {
        ConfigRequest::Path => {
            println!("{}", path.display());
            Ok(true)
        }
        ConfigRequest::Check => file::check_file(&path).map(|(report, ok)| {
            print!("{report}");
            ok
        }),
        ConfigRequest::Edit => edit(&path),
    };
    match done {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("screepy: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn never() -> Result<()> {
    bail!("the screepy daemon is not running")
}

fn bug_report() -> String {
    let asked = ipc::send(&ipc::Command::Facts, never);
    let (daemon, mut rows) = match asked {
        Ok(reply) if reply.ok => (Some(reply.version), report::daemon_rows(&reply.text)),
        Ok(reply) => (
            Some(reply.version),
            vec![(
                "all".to_owned(),
                "unknown (the running daemon is older than this command)".to_owned(),
            )],
        ),
        Err(_) => (None, vec![("all".to_owned(), report::NO_DAEMON.to_owned())]),
    };
    let login = report::take_row(&mut rows, service::ROW)
        .unwrap_or_else(|| "unknown (asked of the daemon)".to_owned());
    let displays = Sys::displays()
        .map(|found| {
            found
                .iter()
                .enumerate()
                .map(|(i, d)| {
                    report::display_line(
                        i + 1,
                        (d.output.width, d.output.height),
                        (d.output.x, d.output.y),
                        d.scale,
                        d.pixels,
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let language = Sys::languages()
        .into_iter()
        .next()
        .unwrap_or_else(|| "unknown".to_owned());
    report::finish(&report::Facts {
        version: ipc::VERSION.to_owned(),
        install: report::install(),
        system: format!("{}, language {language}", Sys::os_version()),
        hardware: Sys::hardware(),
        displays,
        permissions: rows,
        tools: report::tools(),
        daemon,
        service: format!("{}: {login}", service::ROW),
        log_path: log::path().map_or_else(|| "unknown".to_owned(), |p| p.display().to_string()),
        log: log::tail(report::LOG_LINES),
    })
}

fn print_setup() -> ExitCode {
    let own = std::env::current_exe()
        .ok()
        .map(|p| p.display().to_string());
    let exe = setup::binary(
        &setup::BREW_BINARIES,
        |path| std::path::Path::new(path).exists(),
        own.as_deref(),
    );
    print!("{}", setup::text(&Config::load().keys, &exe));
    ExitCode::SUCCESS
}

fn restart() -> ExitCode {
    log::init("cli");
    if let Err(e) = files::ensure_runtime_dir() {
        screepy_core::log_error!("{e:#}");
        return ExitCode::FAILURE;
    }
    match ipc::restart(launch::start_daemon) {
        Ok(done) => {
            println!("{}", done.message());
            ExitCode::SUCCESS
        }
        Err(e) => {
            screepy_core::log_error!("restart: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn started_by_launchd() -> bool {
    let inside = std::env::current_exe()
        .ok()
        .map(|p| p.canonicalize().unwrap_or(p))
        .is_some_and(|exe| launch::bundle_of(&exe).is_some());
    inside && std::os::unix::process::parent_id() == 1
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    prepare();
    let bundle = std::env::var("__CFBundleIdentifier").ok();
    if cli::launched_as_app(&args, bundle.as_deref(), started_by_launchd()) {
        return daemon();
    }
    let parsed = Cli::parse();
    let action = match cli::action(&parsed) {
        Ok(action) => action,
        Err(e) => {
            eprintln!("screepy: {e}");
            return ExitCode::from(2);
        }
    };
    match action {
        Action::Run(Invocation::Daemon) => daemon(),
        Action::Run(Invocation::Help) => {
            let _ = cli::command().print_help();
            ExitCode::SUCCESS
        }
        Action::Run(Invocation::Send(cmd)) => {
            log::init("cli");
            hint::maybe_show(&Invocation::Send(cmd.clone()));
            if let Err(e) = files::ensure_runtime_dir() {
                screepy_core::log_error!("{e:#}");
                return ExitCode::FAILURE;
            }
            match ipc::send(&cmd, launch::start_daemon) {
                Ok(reply) => {
                    ipc::warn_if_stale(&cmd, &reply);
                    if reply.ok {
                        match print_reply(&reply) {
                            Ok(()) => ExitCode::SUCCESS,
                            Err(e) => {
                                eprintln!("screepy: {e}");
                                ExitCode::FAILURE
                            }
                        }
                    } else if matches!(cmd, ipc::Command::Window { .. }) {
                        eprintln!("screepy: {}: {}", cmd.word(), reply.error);
                        let kept = screepy_core::window::log_line(&reply.error);
                        log::record(log::Level::Error, &format!("{}: {kept}", cmd.word()));
                        ExitCode::FAILURE
                    } else {
                        screepy_core::log_error!("{}: {}", cmd.word(), reply.error);
                        ExitCode::FAILURE
                    }
                }
                Err(e) if !cmd.starts_daemon() => {
                    eprintln!("screepy: {e:#}");
                    ExitCode::FAILURE
                }
                Err(e) => {
                    screepy_core::log_error!("{}: {e:#}", cmd.word());
                    ExitCode::FAILURE
                }
            }
        }
        Action::Log(request) => match log::run(request, bug_report) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("screepy: {e:#}");
                ExitCode::FAILURE
            }
        },
        Action::Config(request) => config(request),
        Action::Setup => print_setup(),
        Action::Restart => restart(),
        Action::Completions(shell) => {
            cli::completions(shell, &mut std::io::stdout().lock());
            ExitCode::SUCCESS
        }
        Action::Manpage(dir) => match cli::manpages(dir.as_deref()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("screepy: {e:#}");
                ExitCode::FAILURE
            }
        },
    }
}

fn print_reply(reply: &ipc::Reply) -> std::io::Result<()> {
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    out.write_all(reply.text.as_bytes())?;
    if !reply.data.is_empty() {
        let path = std::path::Path::new(&reply.data);
        let bytes = std::fs::read(path);
        let _ = std::fs::remove_file(path);
        out.write_all(&bytes?)?;
    }
    out.flush()
}
