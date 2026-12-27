//! Parsing of due dates as people type them.

use chrono::{Datelike, Days, NaiveDate, Weekday};

pub const FORMATS: &str = "YYYY-MM-DD, today, tomorrow, a weekday (fri) or an offset (+3d, +2w)";

/// `today` is a parameter so the result does not depend on the clock.
pub fn parse(input: &str, today: NaiveDate) -> Result<NaiveDate, String> {
    let input = input.trim().to_lowercase();

    let date = match input.as_str() {
        "today" => Some(today),
        "tomorrow" => today.checked_add_days(Days::new(1)),
        other => parse_offset(other, today)
            .or_else(|| parse_weekday(other, today))
            .or_else(|| NaiveDate::parse_from_str(other, "%Y-%m-%d").ok()),
    };

    // Four-digit years only: "26-12-30" would otherwise mean the year 26.
    date.filter(|date| (1000..=9999).contains(&date.year()))
        .ok_or_else(|| format!("expected {FORMATS}"))
}

/// `+3d` or `+2w`.
fn parse_offset(input: &str, today: NaiveDate) -> Option<NaiveDate> {
    let offset = input.strip_prefix('+')?;
    let (amount, days_per_unit) = if let Some(days) = offset.strip_suffix('d') {
        (days, 1)
    } else {
        (offset.strip_suffix('w')?, 7)
    };
    let amount: u32 = amount.parse().ok()?;
    today.checked_add_days(Days::new(u64::from(amount) * days_per_unit))
}

/// The next such weekday, never today: on a Friday, "fri" is a week away.
fn parse_weekday(input: &str, today: NaiveDate) -> Option<NaiveDate> {
    let weekday: Weekday = input.parse().ok()?;
    today
        .iter_days()
        .skip(1)
        .find(|date| date.weekday() == weekday)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Wednesday.
    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 30).unwrap()
    }

    fn parsed(input: &str) -> String {
        parse(input, today()).unwrap().to_string()
    }

    #[test]
    fn absolute_and_named_dates() {
        assert_eq!(parsed("2027-02-28"), "2027-02-28");
        assert_eq!(parsed("today"), "2026-12-30");
        assert_eq!(parsed("Tomorrow"), "2026-12-31");
    }

    #[test]
    fn offsets_cross_the_year() {
        assert_eq!(parsed("+3d"), "2027-01-02");
        assert_eq!(parsed("+2w"), "2027-01-13");
    }

    #[test]
    fn weekdays_are_always_in_the_future() {
        assert_eq!(parsed("fri"), "2027-01-01");
        assert_eq!(parsed("wednesday"), "2027-01-06");
    }

    #[test]
    fn rejects_what_it_does_not_understand() {
        for input in [
            "",
            "someday",
            "2026-02-30",
            "26-12-30",
            "+d",
            "+-1d",
            "+4000000000w",
        ] {
            assert!(parse(input, today()).is_err(), "{input:?} was accepted");
        }
    }
}
