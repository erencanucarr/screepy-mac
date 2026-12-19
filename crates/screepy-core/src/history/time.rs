#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Age {
    Now,
    Seconds(u32),
    Minutes(u32),
    Hours(u32),
    Days(u32),
}

pub const JUST_NOW: i64 = 5;
const MINUTE: i64 = 60;
const HOUR: i64 = 3600;
const DAY: i64 = 86_400;

pub fn age(now: i64, at: i64) -> Age {
    let d = (now - at).max(0);
    let count = |n: i64| u32::try_from(n).unwrap_or(u32::MAX);
    if d < JUST_NOW {
        Age::Now
    } else if d < MINUTE {
        Age::Seconds(count(d))
    } else if d < HOUR {
        Age::Minutes(count(d / MINUTE))
    } else if d < DAY {
        Age::Hours(count(d / HOUR))
    } else {
        Age::Days(count(d / DAY))
    }
}

fn until_change(now: i64, at: i64) -> i64 {
    let d = (now - at).max(0);
    if d < JUST_NOW {
        JUST_NOW - d
    } else if d < MINUTE {
        1
    } else if d < HOUR {
        MINUTE - d % MINUTE
    } else if d < DAY {
        HOUR - d % HOUR
    } else {
        DAY - d % DAY
    }
}

pub const LONGEST_WAIT: u64 = 60;

pub fn next_change(now: i64, ats: impl IntoIterator<Item = i64>) -> u64 {
    let soonest = ats
        .into_iter()
        .map(|at| until_change(now, at))
        .min()
        .unwrap_or(MINUTE);
    u64::try_from(soonest).unwrap_or(1).clamp(1, LONGEST_WAIT)
}

pub fn expired(now: i64, at: i64, hours: u32) -> bool {
    now - at >= i64::from(hours) * HOUR
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kept {
    Hours(u32),
    Days(u32),
}

pub fn kept(hours: u32) -> Kept {
    if hours >= 48 && hours.is_multiple_of(24) {
        Kept::Days(hours / 24)
    } else {
        Kept::Hours(hours)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ages_step_from_now_to_days() {
        assert_eq!(age(100, 100), Age::Now);
        assert_eq!(age(104, 100), Age::Now);
        assert_eq!(age(105, 100), Age::Seconds(5));
        assert_eq!(age(108, 100), Age::Seconds(8));
        assert_eq!(age(159, 100), Age::Seconds(59));
        assert_eq!(age(160, 100), Age::Minutes(1));
        assert_eq!(age(100 + 119, 100), Age::Minutes(1));
        assert_eq!(age(100 + 120, 100), Age::Minutes(2));
        assert_eq!(age(100 + 3599, 100), Age::Minutes(59));
        assert_eq!(age(100 + 3600, 100), Age::Hours(1));
        assert_eq!(age(100 + 3 * 3600 + 5, 100), Age::Hours(3));
        assert_eq!(age(100 + 86_399, 100), Age::Hours(23));
        assert_eq!(age(100 + 86_400, 100), Age::Days(1));
        assert_eq!(age(100 + 29 * 86_400, 100), Age::Days(29));
    }

    #[test]
    fn a_clock_that_went_back_reads_as_now() {
        assert_eq!(age(100, 5000), Age::Now);
        assert_eq!(next_change(100, [5000]), 5);
        assert!(!expired(100, 5000, 1));
    }

    #[test]
    fn the_label_is_refreshed_when_the_next_one_is_due() {
        assert_eq!(next_change(100, [100]), 5);
        assert_eq!(next_change(103, [100]), 2);
        assert_eq!(next_change(120, [100]), 1);
        assert_eq!(next_change(100 + 70, [100]), 50);
        assert_eq!(next_change(100 + 119, [100]), 1);
        assert_eq!(next_change(100 + 2 * 3600 + 10, [100]), 60);
        assert_eq!(next_change(100 + 3600 - 3, [100]), 3);
        assert_eq!(next_change(100 + 2 * 3600 - 20, [100]), 20);
        assert_eq!(next_change(1000, [100, 990, 400]), 1);
        assert_eq!(next_change(1000, [100, 400]), 60);
        assert_eq!(next_change(1000, []), 60);
    }

    #[test]
    fn entries_expire_at_the_hour_they_were_given() {
        assert!(!expired(1000 + 24 * 3600 - 1, 1000, 24));
        assert!(expired(1000 + 24 * 3600, 1000, 24));
        assert!(expired(1000 + 3600, 1000, 1));
        assert!(!expired(1000 + 3599, 1000, 1));
        assert!(expired(1000, 1000, 0));
    }

    #[test]
    fn whole_days_are_named_as_days() {
        assert_eq!(kept(24), Kept::Hours(24));
        assert_eq!(kept(1), Kept::Hours(1));
        assert_eq!(kept(36), Kept::Hours(36));
        assert_eq!(kept(48), Kept::Days(2));
        assert_eq!(kept(72), Kept::Days(3));
        assert_eq!(kept(720), Kept::Days(30));
    }
}
