use log::{Level, LevelFilter, Log, Metadata, Record};

struct Sink;

static SINK: Sink = Sink;

pub fn level(level: Level) -> Option<screepy_core::log::Level> {
    match level {
        Level::Error => Some(screepy_core::log::Level::Error),
        Level::Warn => Some(screepy_core::log::Level::Warn),
        Level::Info | Level::Debug | Level::Trace => None,
    }
}

pub fn line(target: &str, message: &str) -> String {
    let flat = message.split_whitespace().collect::<Vec<_>>().join(" ");
    if target.is_empty() {
        flat
    } else {
        format!("{target}: {flat}")
    }
}

impl Log for Sink {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        level(metadata.level()).is_some()
    }

    fn log(&self, record: &Record<'_>) {
        let Some(level) = level(record.level()) else {
            return;
        };
        let text = line(record.target(), &record.args().to_string());
        eprintln!("screepy: {text}");
        screepy_core::log::record(level, &text);
    }

    fn flush(&self) {}
}

pub fn install() {
    if log::set_logger(&SINK).is_ok() {
        log::set_max_level(LevelFilter::Warn);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_warnings_and_errors_reach_the_log() {
        assert!(level(Level::Error).is_some());
        assert!(level(Level::Warn).is_some());
        assert!(level(Level::Info).is_none());
        assert!(level(Level::Trace).is_none());
        assert_eq!(
            line(
                "gpui::window",
                "handling resize:\n  RefCell already borrowed"
            ),
            "gpui::window: handling resize: RefCell already borrowed"
        );
        assert_eq!(line("", "x"), "x");
    }
}
