//! A message's time as the person reads it: its hour and minute today,
//! its day and month before.

/// Seconds a day.
const DAY: i64 = 86_400;

/// `date` (Unix seconds) shown `offset` minutes east of UTC, when it is
/// `now` (Unix milliseconds): `14:05` today, `07.12` before.
#[must_use]
pub fn short(date: i32, now: i64, offset: i32) -> String {
    let east = i64::from(offset) * 60;
    let local = i64::from(date) + east;
    let today = (now / 1000 + east).div_euclid(DAY);
    let day = local.div_euclid(DAY);
    if day == today {
        let seconds = local.rem_euclid(DAY);
        return format!("{:02}:{:02}", seconds / 3600, seconds % 3600 / 60);
    }
    let (month, day_of_month) = month_and_day(day);
    format!("{day_of_month:02}.{month:02}")
}

/// The month and its day of the day `days` after 1 January 1970.
fn month_and_day(days: i64) -> (i64, i64) {
    // Howard Hinnant's days-to-civil, the year left out.
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let of_era = shifted - era * 146_097;
    let of_year_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * of_year_era + of_year_era / 4 - of_year_era / 100);
    let month_index = (5 * of_year + 2) / 153;
    let day = of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 { month_index + 3 } else { month_index - 9 };
    (month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-12-09 12:00:00 UTC.
    const NOON: i64 = 1_796_817_600_000;

    #[test]
    fn today_shows_its_time_and_before_its_day() {
        let tashkent = 300;
        assert_eq!(short(1_796_817_600, NOON, tashkent), "17:00");
        assert_eq!(short(1_796_817_600 - 2 * 86_400, NOON, tashkent), "07.12");
        assert_eq!(short(1_767_225_600, NOON, 0), "01.01", "2026's first day");
    }
}
