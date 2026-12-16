use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow};

use super::{Command, Reply, VERSION, server, socket_path};

pub const START_PATIENCE: Duration = Duration::from_secs(10);
pub const STOP_PATIENCE: Duration = Duration::from_secs(10);

const POLL: Duration = Duration::from_millis(40);
const ATTEMPT: Duration = Duration::from_secs(3);

fn connect(path: &Path) -> Option<UnixStream> {
    UnixStream::connect(path).ok()
}

fn wait_for(path: &Path, patience: Duration) -> Result<UnixStream> {
    let start = Instant::now();
    while start.elapsed() < patience {
        if let Some(s) = connect(path) {
            return Ok(s);
        }
        std::thread::sleep(POLL);
    }
    Err(anyhow!("the screepy daemon did not start"))
}

fn exchange(mut stream: UnixStream, cmd: &Command) -> Result<Reply> {
    stream.set_read_timeout(Some(Duration::from_secs(30)))?;
    let mut line = serde_json::to_string(cmd)?;
    line.push('\n');
    stream.write_all(line.as_bytes())?;
    let mut answer = String::new();
    BufReader::new(stream).read_line(&mut answer)?;
    if answer.trim().is_empty() {
        return Ok(Reply::ok());
    }
    Ok(serde_json::from_str(answer.trim())?)
}

pub fn send(cmd: &Command, start: impl FnOnce() -> Result<()>) -> Result<Reply> {
    send_to(&socket_path(), cmd, start, START_PATIENCE)
}

pub fn send_to(
    path: &Path,
    cmd: &Command,
    start: impl FnOnce() -> Result<()>,
    patience: Duration,
) -> Result<Reply> {
    let stream = match connect(path) {
        Some(s) => s,
        None if !cmd.starts_daemon() => {
            return Err(anyhow!("the screepy daemon is not running"));
        }
        None => {
            start()?;
            wait_for(path, patience)?
        }
    };
    exchange(stream, cmd)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Restarted {
    pub stopped: Option<String>,
    pub started: String,
}

impl Restarted {
    pub fn message(&self) -> String {
        match self.stopped.as_deref() {
            None => format!("started screepy {}", self.started),
            Some("") => format!("stopped an older daemon, started screepy {}", self.started),
            Some(old) => format!("stopped screepy {old}, started screepy {}", self.started),
        }
    }
}

fn gone(path: &Path) -> bool {
    connect(path).is_none() && matches!(server::try_lock(path), Ok(Some(_)))
}

pub fn restart(start: impl Fn() -> Result<()>) -> Result<Restarted> {
    restart_at(&socket_path(), start, STOP_PATIENCE, START_PATIENCE)
}

pub fn restart_at(
    path: &Path,
    start: impl Fn() -> Result<()>,
    stop_patience: Duration,
    start_patience: Duration,
) -> Result<Restarted> {
    let stopped = match connect(path) {
        Some(stream) => Some(exchange(stream, &Command::Quit)?.version),
        None => None,
    };
    let asked = Instant::now();
    while !gone(path) {
        if asked.elapsed() >= stop_patience {
            return Err(anyhow!("the running screepy daemon did not stop"));
        }
        std::thread::sleep(POLL);
    }
    let asked = Instant::now();
    let stream = loop {
        start()?;
        let left = start_patience.saturating_sub(asked.elapsed());
        match wait_for(path, left.min(ATTEMPT)) {
            Ok(stream) => break stream,
            Err(e) if asked.elapsed() >= start_patience => return Err(e),
            Err(_) => {}
        }
    };
    let reply = exchange(stream, &Command::Ping)?;
    Ok(Restarted {
        stopped,
        started: reply.version,
    })
}

// ---- stale daemon

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stale {
    Unversioned,
    Version(String),
}

pub fn stale(cmd: &Command, reply: &Reply, own: &str) -> Option<Stale> {
    if matches!(cmd, Command::Quit) || reply.version == own {
        None
    } else if reply.version.is_empty() {
        Some(Stale::Unversioned)
    } else {
        Some(Stale::Version(reply.version.clone()))
    }
}

pub fn stale_message(stale: &Stale, own: &str) -> String {
    let from = match stale {
        Stale::Unversioned => "an older version".to_owned(),
        Stale::Version(v) => format!("screepy {v}"),
    };
    format!(
        "the running daemon is from {from}, not screepy {own}; \
run `screepy restart` to start this version"
    )
}

pub fn warn_if_stale(cmd: &Command, reply: &Reply) {
    if let Some(found) = stale(cmd, reply, VERSION) {
        let message = stale_message(&found, VERSION);
        crate::log_warn!("{message}");
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::ipc::server;
    use crate::shot::{Kind, Mode};

    fn reply(version: &str) -> Reply {
        Reply {
            ok: true,
            error: String::new(),
            version: version.to_owned(),
            ..Reply::ok()
        }
    }

    #[test]
    fn matching_daemons_are_not_stale() {
        assert_eq!(stale(&Command::Screen, &reply("0.2.0"), "0.2.0"), None);
        assert_eq!(stale(&Command::Screen, &Reply::ok(), VERSION), None);
    }

    #[test]
    fn other_versions_are_stale() {
        assert_eq!(
            stale(&Command::Screen, &reply("0.1.9"), "0.2.0"),
            Some(Stale::Version("0.1.9".into()))
        );
        assert_eq!(
            stale(&Command::Screen, &reply(""), "0.2.0"),
            Some(Stale::Unversioned)
        );
        assert_eq!(stale(&Command::Quit, &reply(""), "0.2.0"), None);
    }

    #[test]
    fn message_names_the_fix() {
        assert_eq!(
            stale_message(&Stale::Version("0.1.9".into()), "0.2.0"),
            "the running daemon is from screepy 0.1.9, not screepy 0.2.0; \
run `screepy restart` to start this version"
        );
        assert!(stale_message(&Stale::Unversioned, "0.2.0").contains("an older version"));
    }

    #[test]
    fn commands_cross_the_socket_and_come_back() {
        let dir = std::env::temp_dir().join(format!("screepy-ipc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let sock = dir.join("screepy.sock");
        let quick = Duration::from_millis(300);
        let never = || -> Result<()> { panic!("must not start a daemon") };

        let err = send_to(&sock, &Command::Ping, never, quick).unwrap_err();
        assert_eq!(err.to_string(), "the screepy daemon is not running");

        let starts = AtomicUsize::new(0);
        let err = send_to(
            &sock,
            &Command::Screen,
            || {
                starts.fetch_add(1, Ordering::SeqCst);
                Ok(())
            },
            quick,
        )
        .unwrap_err();
        assert_eq!(err.to_string(), "the screepy daemon did not start");
        assert_eq!(starts.load(Ordering::SeqCst), 1);
        let err = send_to(&sock, &Command::Screen, || Err(anyhow!("no bundle")), quick);
        assert_eq!(err.unwrap_err().to_string(), "no bundle");

        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        let handler = move |cmd: Command| {
            let answer = match &cmd {
                Command::Reload => Reply::err("line 3: bad value"),
                _ => Reply::ok(),
            };
            log.lock().unwrap().push(cmd);
            answer
        };
        let open = Command::Open {
            kind: Kind::Photo,
            mode: Some(Mode::Window),
        };
        let listening = {
            let sock = sock.clone();
            let handler = handler.clone();
            move || server::listen_at(&sock, handler)
        };
        assert_eq!(
            send_to(&sock, &open, listening, quick).unwrap(),
            Reply::ok()
        );
        assert!(server::listen_at(&sock, handler).is_err());
        assert_eq!(
            send_to(&sock, &Command::Ping, never, quick).unwrap(),
            Reply::ok()
        );
        let failed = send_to(&sock, &Command::Reload, never, quick).unwrap();
        assert!(!failed.ok);
        assert_eq!(failed.error, "line 3: bad value");
        assert_eq!(
            *seen.lock().unwrap(),
            [open, Command::Ping, Command::Reload]
        );

        let mut raw = UnixStream::connect(&sock).unwrap();
        raw.write_all(b"{\"cmd\":\"dance\"}\n").unwrap();
        let mut answer = String::new();
        BufReader::new(raw).read_line(&mut answer).unwrap();
        assert!(answer.contains("bad request"));

        server::remove_socket();
        assert!(!sock.exists());

        let quitting = |cmd: Command| {
            if cmd == Command::Quit {
                server::remove_socket();
            }
            reply("0.0.1")
        };
        server::listen_at(&sock, quitting).unwrap();
        let again = {
            let sock = sock.clone();
            move || server::listen_at(&sock, |_| Reply::ok())
        };
        assert_eq!(
            restart_at(&sock, again, quick, quick).unwrap(),
            Restarted {
                stopped: Some("0.0.1".into()),
                started: VERSION.into()
            }
        );
        server::remove_socket();
        assert!(!sock.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn restart_reports_what_stopped_and_what_started() {
        let fresh = Restarted {
            stopped: None,
            started: "0.2.0".into(),
        };
        assert_eq!(fresh.message(), "started screepy 0.2.0");
        let old = Restarted {
            stopped: Some("0.1.9".into()),
            ..fresh.clone()
        };
        assert_eq!(
            old.message(),
            "stopped screepy 0.1.9, started screepy 0.2.0"
        );
        let older = Restarted {
            stopped: Some(String::new()),
            ..fresh
        };
        assert_eq!(
            older.message(),
            "stopped an older daemon, started screepy 0.2.0"
        );
    }

    #[test]
    fn restart_waits_for_the_socket_before_it_gives_up() {
        let dir = std::env::temp_dir().join(format!("screepy-restart-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let sock = dir.join("screepy.sock");
        let quick = Duration::from_millis(200);
        let starts = AtomicUsize::new(0);
        let err = restart_at(
            &sock,
            || {
                starts.fetch_add(1, Ordering::SeqCst);
                Ok(())
            },
            quick,
            quick,
        )
        .unwrap_err();
        assert_eq!(err.to_string(), "the screepy daemon did not start");
        assert!(starts.load(Ordering::SeqCst) >= 1);
        let err = restart_at(&sock, || Err(anyhow!("no bundle")), quick, quick).unwrap_err();
        assert_eq!(err.to_string(), "no bundle");
        let held = server::try_lock(&sock).unwrap().unwrap();
        let never = || -> Result<()> { panic!("must not start while the old daemon lives") };
        let err = restart_at(&sock, never, quick, quick).unwrap_err();
        assert_eq!(err.to_string(), "the running screepy daemon did not stop");
        drop(held);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
