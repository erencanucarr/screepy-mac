use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const LOG_LINES: usize = 30;

pub const TOOLS: [(&str, Option<&str>); 2] =
    [("brew", Some("--version")), ("skhd", Some("--version"))];

pub const CASKROOMS: [&str; 2] = ["/opt/homebrew/Caskroom", "/usr/local/Caskroom"];

pub const CASK: &str = "screepy";

pub const NO_DAEMON: &str = "unknown (the daemon is not running; start it with `screepy open`)";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tool {
    pub name: String,
    pub path: Option<String>,
    pub version: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    pub version: String,
    pub install: String,
    pub system: String,
    pub hardware: String,
    pub displays: Vec<String>,
    pub permissions: Vec<(String, String)>,
    pub tools: Vec<Tool>,
    pub daemon: Option<String>,
    pub service: String,
    pub log_path: String,
    pub log: Vec<String>,
}

fn bundle_of(exe: &Path) -> Option<&Path> {
    exe.ancestors()
        .find(|p| p.extension().is_some_and(|e| e == "app"))
}

pub fn install_kind(exe: &Path, home: Option<&Path>, cask: bool) -> String {
    let shown = exe.display();
    let Some(bundle) = bundle_of(exe) else {
        return if exe.components().any(|c| c.as_os_str() == "target") {
            format!("source build outside an app bundle ({shown})")
        } else {
            format!("outside an app bundle ({shown})")
        };
    };
    let dir = bundle.parent().unwrap_or(Path::new("/"));
    let applications =
        dir == Path::new("/Applications") || home.is_some_and(|h| dir == h.join("Applications"));
    if applications && cask {
        format!("Homebrew cask ({shown})")
    } else if applications {
        format!("manual install ({shown})")
    } else if dir.file_name().is_some_and(|n| n == "dist") {
        format!("source build ({shown})")
    } else {
        format!("app bundle outside Applications ({shown})")
    }
}

pub fn caskrooms(prefix: Option<&Path>) -> Vec<PathBuf> {
    prefix
        .map(|p| p.join("Caskroom"))
        .into_iter()
        .chain(CASKROOMS.iter().map(PathBuf::from))
        .collect()
}

pub fn cask_in(rooms: &[PathBuf]) -> bool {
    rooms.iter().any(|room| room.join(CASK).is_dir())
}

pub fn version_line(tool: &str, output: &str) -> Option<String> {
    let first = output.lines().map(str::trim).find(|l| !l.is_empty())?;
    let cut = first.split(" Copyright").next().unwrap_or(first);
    let cut = cut
        .split_once(char::is_whitespace)
        .filter(|(head, _)| {
            head.to_lowercase().ends_with(tool) || head.strip_suffix("-version") == Some(tool)
        })
        .map(|(_, rest)| rest.trim().trim_start_matches("version").trim())
        .filter(|rest| !rest.is_empty())
        .unwrap_or(cut);
    Some(cut.chars().take(60).collect())
}

fn bounded(rest: &str) -> bool {
    !rest
        .chars()
        .next()
        .is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '-')
}

fn replace_bounded(text: &str, needle: &str, with: &str) -> String {
    if needle.is_empty() {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(needle) {
        let after = &rest[at + needle.len()..];
        out.push_str(&rest[..at]);
        out.push_str(if bounded(after) { with } else { needle });
        rest = after;
    }
    out.push_str(rest);
    out
}

const SHARED: [&str; 2] = ["Shared", "USER"];

fn mask_home_dirs(text: &str, root: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(root) {
        let after = &rest[at + root.len()..];
        let end = after
            .find(|c: char| c == '/' || c.is_whitespace() || "\"'`:;,)".contains(c))
            .unwrap_or(after.len());
        let name = &after[..end];
        out.push_str(&rest[..at]);
        out.push_str(root);
        out.push_str(if end == 0 || SHARED.contains(&name) {
            name
        } else {
            "USER"
        });
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

pub fn redact(text: &str, home: Option<&str>, user: Option<&str>) -> String {
    let mut out = text.to_owned();
    if let Some(home) = home
        .map(|h| h.trim_end_matches('/'))
        .filter(|h| h.len() > 1)
    {
        out = replace_bounded(&out, home, "~");
    }
    for root in ["/Users/", "/home/"] {
        out = mask_home_dirs(&out, root);
    }
    if let Some(user) = user.filter(|u| u.len() > 1) {
        out = replace_bounded(&out, &format!("/{user}"), "/USER");
    }
    out
}

fn rows(out: &mut String, label: &str, lines: &[String]) {
    for (i, l) in lines.iter().enumerate() {
        let head = if i == 0 { label } else { "" };
        out.push_str(&format!("{head:<12} {l}\n"));
    }
}

fn daemon_line(f: &Facts) -> String {
    match f.daemon.as_deref() {
        None => "not running".to_owned(),
        Some(v) if v == f.version => format!("running ({v})"),
        Some("") => "running (an older version; restart it with `screepy restart`)".to_owned(),
        Some(v) => format!("running ({v}; restart it with `screepy restart`)"),
    }
}

pub fn render(f: &Facts) -> String {
    let mut out = String::from("```text\n");
    rows(&mut out, "screepy", std::slice::from_ref(&f.version));
    rows(&mut out, "install", std::slice::from_ref(&f.install));
    rows(&mut out, "macos", std::slice::from_ref(&f.system));
    rows(&mut out, "hardware", std::slice::from_ref(&f.hardware));
    if f.displays.is_empty() {
        rows(&mut out, "displays", &["unknown".to_owned()]);
    } else {
        rows(&mut out, "displays", &f.displays);
    }
    let width = f
        .permissions
        .iter()
        .map(|(n, _)| n.len())
        .max()
        .unwrap_or(0);
    let permissions: Vec<String> = f
        .permissions
        .iter()
        .map(|(name, state)| format!("{name:<width$}  {state}"))
        .collect();
    rows(&mut out, "permissions", &permissions);
    let width = f.tools.iter().map(|t| t.name.len()).max().unwrap_or(0);
    let tools: Vec<String> = f
        .tools
        .iter()
        .map(|t| match (&t.path, &t.version) {
            (None, _) => format!("{:<width$}  missing", t.name),
            (Some(p), Some(v)) => format!("{:<width$}  {v} ({p})", t.name),
            (Some(p), None) => format!("{:<width$}  found ({p})", t.name),
        })
        .collect();
    rows(&mut out, "tools", &tools);
    rows(&mut out, "daemon", &[daemon_line(f)]);
    rows(&mut out, "service", std::slice::from_ref(&f.service));
    let shown = f.log.len();
    rows(
        &mut out,
        "log",
        &[if shown == 0 {
            format!("{} (empty)", f.log_path)
        } else {
            format!("{} (last {shown} lines)", f.log_path)
        }],
    );
    for l in &f.log {
        out.push_str(&l.replace("```", "'''"));
        out.push('\n');
    }
    out.push_str("```\n");
    out
}

pub fn display_line(
    index: usize,
    points: (f64, f64),
    origin: (f64, f64),
    scale: f64,
    pixels: (u32, u32),
) -> String {
    format!(
        "{index}: {} x {} pt at ({}, {}), scale {}, {} x {} px",
        points.0, points.1, origin.0, origin.1, scale, pixels.0, pixels.1
    )
}

pub fn daemon_rows(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(name, state)| (name.to_owned(), state.to_owned()))
        .collect()
}

pub fn take_row(rows: &mut Vec<(String, String)>, name: &str) -> Option<String> {
    let at = rows.iter().position(|(n, _)| n == name)?;
    Some(rows.remove(at).1)
}

fn find_on_path(name: &str) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .chain(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from))
        .map(|dir| dir.join(name))
        .find(|p| {
            std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
}

fn output_of(path: &Path, arg: &str) -> Option<String> {
    let mut child = Command::new(path)
        .arg(arg)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(20));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let out = child.wait_with_output().ok()?;
    let text = if out.stdout.iter().any(|b| !b.is_ascii_whitespace()) {
        out.stdout
    } else {
        out.stderr
    };
    Some(String::from_utf8_lossy(&text).into_owned())
}

pub fn tool(name: &str, flag: Option<&str>) -> Tool {
    let path = find_on_path(name);
    let version = match (&path, flag) {
        (Some(p), Some(flag)) => output_of(p, flag).and_then(|o| version_line(name, &o)),
        _ => None,
    };
    Tool {
        name: name.to_owned(),
        path: path.map(|p| p.display().to_string()),
        version,
    }
}

pub fn tools() -> Vec<Tool> {
    TOOLS.iter().map(|(name, flag)| tool(name, *flag)).collect()
}

pub fn install() -> String {
    let home = dirs::home_dir();
    let prefix = std::env::var_os("HOMEBREW_PREFIX").map(PathBuf::from);
    std::env::current_exe()
        .and_then(std::fs::canonicalize)
        .map_or_else(
            |_| "unknown".to_owned(),
            |exe| {
                install_kind(
                    &exe,
                    home.as_deref(),
                    cask_in(&caskrooms(prefix.as_deref())),
                )
            },
        )
}

pub fn finish(facts: &Facts) -> String {
    let home = dirs::home_dir().map(|h| h.display().to_string());
    let user = std::env::var("USER")
        .or_else(|_| std::env::var("LOGNAME"))
        .ok();
    redact(&render(facts), home.as_deref(), user.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_kinds() {
        let home = Path::new("/Users/u");
        let kind = |p: &str, cask| install_kind(Path::new(p), Some(home), cask);
        let app = "/Applications/Screepy.app/Contents/MacOS/screepy";
        assert!(kind(app, true).starts_with("Homebrew cask ("));
        assert!(kind(app, false).starts_with("manual install ("));
        assert!(
            kind(
                "/Users/u/Applications/Screepy.app/Contents/MacOS/screepy",
                true
            )
            .starts_with("Homebrew cask (")
        );
        assert!(
            kind(
                "/Users/u/src/screepy-mac/dist/Screepy.app/Contents/MacOS/screepy",
                true
            )
            .starts_with("source build (")
        );
        assert!(
            kind(
                "/Users/u/Downloads/Screepy.app/Contents/MacOS/screepy",
                true
            )
            .starts_with("app bundle outside Applications (")
        );
        assert!(
            kind("/Users/u/src/screepy-mac/target/release/screepy", false)
                .starts_with("source build outside an app bundle (")
        );
        assert!(kind("/usr/local/bin/screepy", false).starts_with("outside an app bundle ("));
    }

    #[test]
    fn the_cask_is_found_in_a_caskroom() {
        let root = std::env::temp_dir().join(format!("screepy-report-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let rooms = caskrooms(Some(&root));
        assert_eq!(rooms.len(), 3);
        assert_eq!(rooms[0], root.join("Caskroom"));
        assert!(!cask_in(&rooms[..1]));
        std::fs::create_dir_all(rooms[0].join(CASK)).unwrap();
        assert!(cask_in(&rooms[..1]));
        assert!(cask_in(&rooms));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn version_lines_are_short() {
        assert_eq!(
            version_line("brew", "Homebrew 6.0.3\nHomebrew/homebrew-core (git)"),
            Some("6.0.3".into())
        );
        assert_eq!(
            version_line("skhd", "skhd-version 0.3.9\n"),
            Some("0.3.9".into())
        );
        assert_eq!(
            version_line("tool", "/opt/homebrew/bin/tool 1.2\n"),
            Some("1.2".into())
        );
        assert_eq!(version_line("x", "0.23.93\n"), Some("0.23.93".into()));
        assert_eq!(version_line("x", "  \n"), None);
        assert_eq!(
            version_line("x", &"y".repeat(200)).map(|v| v.len()),
            Some(60)
        );
    }

    #[test]
    fn redacts_home_and_user_names() {
        let r = |t: &str| redact(t, Some("/Users/sam"), Some("sam"));
        assert_eq!(
            r("cannot write /Users/sam/Pictures/a.png"),
            "cannot write ~/Pictures/a.png"
        );
        assert_eq!(r("exe /Users/sam"), "exe ~");
        assert_eq!(
            r("/Users/samuel/x and /Users/other/y"),
            "/Users/USER/x and /Users/USER/y"
        );
        assert_eq!(r("/Users/Shared/x"), "/Users/Shared/x");
        assert_eq!(
            r("/private/var/at/tabs/sam is /opt/per-user/sam/bin/brew"),
            "/private/var/at/tabs/USER is /opt/per-user/USER/bin/brew"
        );
        assert_eq!(
            r("/var/folders/ab/cd123/T/screepy-501/screepy.sock"),
            "/var/folders/ab/cd123/T/screepy-501/screepy.sock"
        );
        assert_eq!(r("/usr/bin/samba sam do"), "/usr/bin/samba sam do");
        assert_eq!(r("ls /Users/ now"), "ls /Users/ now");
        assert_eq!(r("/home/ann/x"), "/home/USER/x");
        assert_eq!(
            redact(
                "/Volumes/Data/ann/x",
                Some("/Volumes/Data/ann"),
                Some("ann")
            ),
            "~/x"
        );
        assert_eq!(redact("/Users/a/x", None, None), "/Users/USER/x");
        assert_eq!(redact("/data/a/x", Some("/"), Some("a")), "/data/a/x");
    }

    #[test]
    fn redaction_is_stable_when_applied_twice() {
        let once = redact("/Users/sam/x /Users/kim/y", Some("/Users/sam"), Some("sam"));
        assert_eq!(once, "~/x /Users/USER/y");
        assert_eq!(redact(&once, Some("/Users/sam"), Some("sam")), once);
    }

    fn facts() -> Facts {
        Facts {
            version: "0.1.0".into(),
            install: "Homebrew cask (/Applications/Screepy.app/Contents/MacOS/screepy)".into(),
            system: "Version 26.7.3 (Build 25H100), language tr-TR".into(),
            hardware: "Mac16,12, Apple M4, arm64".into(),
            displays: vec![
                display_line(1, (1470.0, 956.0), (0.0, 0.0), 2.0, (2940, 1912)),
                display_line(2, (1920.0, 1080.0), (1470.0, -124.0), 1.0, (1920, 1080)),
            ],
            permissions: vec![
                ("screen recording".into(), "granted".into()),
                ("microphone".into(), "not asked".into()),
                ("notifications".into(), "allowed, banners".into()),
            ],
            tools: vec![
                Tool {
                    name: "brew".into(),
                    path: Some("/opt/homebrew/bin/brew".into()),
                    version: Some("6.0.3".into()),
                },
                Tool {
                    name: "skhd".into(),
                    path: None,
                    version: None,
                },
            ],
            daemon: Some("0.1.0".into()),
            service: "start at login: disabled".into(),
            log_path: "/Users/u/Library/Logs/screepy/screepy.log".into(),
            log: vec![
                "2026-01-02 03:04:05 error daemon[7]: capture failed ```".into(),
                "2026-01-02 03:04:06 info  daemon[7]: daemon stopped".into(),
            ],
        }
    }

    #[test]
    fn report_is_one_fenced_block() {
        let text = render(&facts());
        assert!(text.starts_with("```text\nscreepy      0.1.0\n"));
        assert!(text.ends_with("daemon[7]: daemon stopped\n```\n"));
        assert_eq!(text.matches("```").count(), 2);
        assert!(text.contains("install      Homebrew cask (/Applications/Screepy.app"));
        assert!(text.contains("macos        Version 26.7.3 (Build 25H100), language tr-TR\n"));
        assert!(text.contains("hardware     Mac16,12, Apple M4, arm64\n"));
        assert!(
            text.contains("displays     1: 1470 x 956 pt at (0, 0), scale 2, 2940 x 1912 px\n")
        );
        assert!(
            text.contains(
                "             2: 1920 x 1080 pt at (1470, -124), scale 1, 1920 x 1080 px\n"
            )
        );
        assert!(text.contains("permissions  screen recording  granted\n"));
        assert!(text.contains("             microphone        not asked\n"));
        assert!(text.contains("             notifications     allowed, banners\n"));
        assert!(text.contains("tools        brew  6.0.3 (/opt/homebrew/bin/brew)\n"));
        assert!(text.contains("             skhd  missing\n"));
        assert!(text.contains("daemon       running (0.1.0)\n"));
        assert!(text.contains("service      start at login: disabled\n"));
        assert!(text.contains("(last 2 lines)\n"));
        assert!(text.contains("capture failed '''\n"));
    }

    #[test]
    fn the_finished_report_names_neither_home_nor_user() {
        let f = Facts {
            install: "manual install (/Users/sam/Applications/Screepy.app/Contents/MacOS/screepy)"
                .into(),
            log_path: "/Users/sam/Library/Logs/screepy/screepy.log".into(),
            log: vec!["error daemon[7]: cannot write /Users/sam/Pictures/a.png".into()],
            ..facts()
        };
        let text = redact(&render(&f), Some("/Users/sam"), Some("sam"));
        assert!(!text.contains("sam"));
        assert!(text.contains("manual install (~/Applications/Screepy.app"));
        assert!(text.contains("~/Library/Logs/screepy/screepy.log (last 1 lines)"));
        assert!(text.contains("cannot write ~/Pictures/a.png"));
    }

    #[test]
    fn report_flags_a_daemon_from_another_version() {
        let older = Facts {
            daemon: Some(String::new()),
            ..facts()
        };
        assert!(render(&older).contains(
            "daemon       running (an older version; restart it with `screepy restart`)\n"
        ));
        let other = Facts {
            daemon: Some("0.0.9".into()),
            ..facts()
        };
        assert!(
            render(&other)
                .contains("daemon       running (0.0.9; restart it with `screepy restart`)\n")
        );
    }

    #[test]
    fn report_without_a_daemon_or_log() {
        let f = Facts {
            displays: Vec::new(),
            permissions: vec![("all".into(), NO_DAEMON.into())],
            log: Vec::new(),
            daemon: None,
            ..facts()
        };
        let text = render(&f);
        assert!(text.contains("displays     unknown\n"));
        assert!(text.contains(&format!("permissions  all  {NO_DAEMON}\n")));
        assert!(text.contains("daemon       not running\n"));
        assert!(text.contains("screepy.log (empty)\n```\n"));
    }

    #[test]
    fn the_daemon_answers_in_tab_separated_rows() {
        let mut rows = daemon_rows("screen recording\tgranted\nstart at login\tenabled\nnoise\n");
        assert_eq!(rows.len(), 2);
        assert_eq!(
            take_row(&mut rows, "start at login"),
            Some("enabled".into())
        );
        assert_eq!(take_row(&mut rows, "start at login"), None);
        assert_eq!(rows, [("screen recording".into(), "granted".into())]);
    }
}
