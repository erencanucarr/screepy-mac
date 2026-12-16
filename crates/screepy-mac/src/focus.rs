/// Where keyboard focus goes when the overlay closes. The overlay activates Screepy so
/// that macOS applies its cursors; the application that was in front gets focus back
/// unless the user moved on meanwhile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Keep,
    Return(i32),
    Release,
}

pub fn previous(front: Option<i32>, own: i32) -> Option<i32> {
    front.filter(|pid| *pid != own)
}

pub fn after(previous: Option<i32>, front: Option<i32>, own: i32, left_space: bool) -> Move {
    let ours = front == Some(own);
    if left_space {
        return if ours { Move::Release } else { Move::Keep };
    }
    match previous {
        Some(pid) if ours || front == Some(pid) => Move::Return(pid),
        Some(_) => Move::Keep,
        None if ours => Move::Release,
        None => Move::Keep,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWN: i32 = 10;
    const EDITOR: i32 = 20;
    const BROWSER: i32 = 30;

    #[test]
    fn the_application_in_front_is_remembered_unless_it_is_screepy() {
        assert_eq!(previous(Some(EDITOR), OWN), Some(EDITOR));
        assert_eq!(previous(Some(OWN), OWN), None);
        assert_eq!(previous(None, OWN), None);
    }

    #[test]
    fn focus_returns_to_the_application_that_was_in_front() {
        assert_eq!(
            after(Some(EDITOR), Some(OWN), OWN, false),
            Move::Return(EDITOR)
        );
        assert_eq!(
            after(Some(EDITOR), Some(EDITOR), OWN, false),
            Move::Return(EDITOR),
            "the activation may still be on its way"
        );
    }

    #[test]
    fn a_deliberate_switch_is_left_alone() {
        assert_eq!(after(Some(EDITOR), Some(BROWSER), OWN, false), Move::Keep);
        assert_eq!(after(Some(EDITOR), None, OWN, false), Move::Keep);
        assert_eq!(after(None, Some(BROWSER), OWN, false), Move::Keep);
    }

    #[test]
    fn a_space_change_never_pulls_the_old_application_back() {
        assert_eq!(after(Some(EDITOR), Some(OWN), OWN, true), Move::Release);
        assert_eq!(after(Some(EDITOR), Some(BROWSER), OWN, true), Move::Keep);
        assert_eq!(after(Some(EDITOR), Some(EDITOR), OWN, true), Move::Keep);
    }

    #[test]
    fn without_a_previous_application_screepy_only_steps_back() {
        assert_eq!(after(None, Some(OWN), OWN, false), Move::Release);
    }
}
