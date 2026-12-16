use clap::ValueEnum;
use serde::{Deserialize, Serialize};

pub const WHERE: &str = "System Settings > General > Login Items & Extensions";

pub const ROW: &str = "start at login";

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Step {
    Enable,
    Disable,
    Status,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Off,
    On,
    NeedsApproval,
    Unknown,
}

impl State {
    pub fn from_status(status: isize) -> State {
        match status {
            0 | 3 => State::Off,
            1 => State::On,
            2 => State::NeedsApproval,
            _ => State::Unknown,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            State::Off => "disabled",
            State::On => "enabled",
            State::NeedsApproval => "waiting for approval",
            State::Unknown => "unknown",
        }
    }

    pub fn starts(self) -> bool {
        matches!(self, State::On | State::NeedsApproval)
    }
}

pub fn status(state: State) -> String {
    let mut out = format!("{ROW}: {}\n", state.word());
    match state {
        State::NeedsApproval => out.push_str(&format!("Allow Screepy in {WHERE}.\n")),
        State::Unknown => out.push_str(&format!(
            "macOS reported a state Screepy does not know; check Screepy in {WHERE}.\n"
        )),
        State::Off | State::On => {}
    }
    out
}

pub fn enabled(state: State) -> String {
    match state {
        State::On => format!(
            "Screepy starts at login now.\nUndo with `screepy service disable` or in {WHERE}.\n"
        ),
        State::NeedsApproval => format!(
            "Screepy is registered to start at login, but macOS waits for your approval: \
allow it in {WHERE}.\n"
        ),
        State::Off | State::Unknown => format!(
            "macOS accepted the request, but reports start at login as {}.\n",
            state.word()
        ),
    }
}

pub fn disabled(state: State) -> String {
    if state.starts() {
        format!(
            "macOS accepted the request, but reports start at login as {}; remove Screepy \
in {WHERE}.\n",
            state.word()
        )
    } else {
        "Screepy no longer starts at login; it starts on the first capture again.\n".to_owned()
    }
}

pub fn failure(step: Step, why: &str) -> String {
    let what = match step {
        Step::Enable => "turn on",
        Step::Disable => "turn off",
        Step::Status => "read",
    };
    format!("cannot {what} start at login: {why}; it can also be set in {WHERE}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states_follow_the_system_numbers() {
        assert_eq!(State::from_status(0), State::Off);
        assert_eq!(State::from_status(1), State::On);
        assert_eq!(State::from_status(2), State::NeedsApproval);
        assert_eq!(State::from_status(3), State::Off);
        assert_eq!(State::from_status(4), State::Unknown);
        assert_eq!(State::from_status(-1), State::Unknown);
        assert!(State::On.starts() && State::NeedsApproval.starts());
        assert!(!State::Off.starts() && !State::Unknown.starts());
    }

    #[test]
    fn status_says_what_to_do_next() {
        assert_eq!(status(State::On), "start at login: enabled\n");
        assert_eq!(status(State::Off), "start at login: disabled\n");
        assert!(status(State::NeedsApproval).contains("Login Items & Extensions"));
        assert!(status(State::Unknown).contains("Login Items & Extensions"));
    }

    #[test]
    fn enabling_and_disabling_report_the_state_macos_ends_in() {
        assert!(enabled(State::On).starts_with("Screepy starts at login now.\n"));
        assert!(enabled(State::On).contains("screepy service disable"));
        assert!(enabled(State::NeedsApproval).contains("waits for your approval"));
        assert!(enabled(State::Off).contains("as disabled"));
        assert!(disabled(State::Off).starts_with("Screepy no longer starts at login"));
        assert!(disabled(State::On).contains("as enabled"));
    }

    #[test]
    fn failures_name_the_step_and_the_way_out() {
        let text = failure(Step::Enable, "Operation not permitted");
        assert_eq!(
            text,
            "cannot turn on start at login: Operation not permitted; it can also be set in \
System Settings > General > Login Items & Extensions"
        );
        assert!(failure(Step::Disable, "x").starts_with("cannot turn off"));
    }

    #[test]
    fn steps_travel_as_lower_case_words() {
        assert_eq!(serde_json::to_string(&Step::Enable).unwrap(), "\"enable\"");
        assert_eq!(
            serde_json::from_str::<Step>("\"status\"").unwrap(),
            Step::Status
        );
    }
}
