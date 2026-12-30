//! Parsing of due dates as people type them.

use chrono::{Datelike, Days, NaiveDate, Weekday};

use crate::text::fold;

pub const FORMATS: &str =
    "YYYY-MM-DD, day/month, today, tomorrow, a weekday (fri, viernes) or an offset (+3d, +2w)";

/// `today` is a parameter so the result does not depend on the clock.
pub fn parse(input: &str, today: NaiveDate) -> Result<NaiveDate, String> {
    let input = input.trim().to_lowercase();

    let date = match input.as_str() {
        "today" | "hoy" => Some(today),
        "tomorrow" | "mañana" | "manana" => today.checked_add_days(Days::new(1)),
        other => parse_offset(other, today)
            .or_else(|| parse_weekday(other, today))
            .or_else(|| parse_slashes(other, today))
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

/// `15/1` or `15/1/2027`, the day first. Only when that is impossible is it the month: `1/15`.
pub fn parse_slashes(input: &str, today: NaiveDate) -> Option<NaiveDate> {
    let parts: Vec<u32> = input
        .split('/')
        .map(|part| part.parse().ok())
        .collect::<Option<_>>()?;
    let on = |day, month| match parts.get(2) {
        Some(&year) => NaiveDate::from_ymd_opt(year.try_into().ok()?, month, day),
        None => this_or_next_year(month, day, today),
    };
    match parts[..] {
        [first, second] | [first, second, _] => on(first, second).or_else(|| on(second, first)),
        _ => None,
    }
}

/// The next time that day comes, today included.
pub fn this_or_next_year(month: u32, day: u32, today: NaiveDate) -> Option<NaiveDate> {
    // Up to eight years ahead, for 29 February.
    (today.year()..=today.year() + 8)
        .filter_map(|year| NaiveDate::from_ymd_opt(year, month, day))
        .find(|date| *date >= today)
}

/// Spanish names after folding. Leave out "mar" and "dom", as in quick task text.
pub fn spanish_weekday(word: &str) -> Option<Weekday> {
    Some(match word {
        "lunes" | "lun" => Weekday::Mon,
        "martes" => Weekday::Tue,
        "miercoles" | "mie" => Weekday::Wed,
        "jueves" | "jue" => Weekday::Thu,
        "viernes" | "vie" => Weekday::Fri,
        "sabado" | "sabados" | "sab" => Weekday::Sat,
        "domingo" | "domingos" => Weekday::Sun,
        _ => return None,
    })
}

/// The next such weekday, never today: on a Friday, "fri" is a week away.
fn parse_weekday(input: &str, today: NaiveDate) -> Option<NaiveDate> {
    let weekday = input
        .parse()
        .ok()
        .or_else(|| spanish_weekday(&fold(input)))?;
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
        assert_eq!(parsed("sat"), "2027-01-02");
        assert_eq!(parsed("SUN"), "2027-01-03");
        assert_eq!(parsed("wednesday"), "2027-01-06");
    }

    #[test]
    fn spanish_weekdays_and_abbreviations() {
        for (input, expected) in [
            ("lunes", "2027-01-04"),
            ("lun", "2027-01-04"),
            ("martes", "2027-01-05"),
            ("MIÉRCOLES", "2027-01-06"),
            ("miercoles", "2027-01-06"),
            ("mié", "2027-01-06"),
            ("mie", "2027-01-06"),
            ("jueves", "2026-12-31"),
            ("jue", "2026-12-31"),
            ("viernes", "2027-01-01"),
            ("Vie", "2027-01-01"),
            ("sábado", "2027-01-02"),
            ("sabado", "2027-01-02"),
            ("sábados", "2027-01-02"),
            ("SÁB", "2027-01-02"),
            ("sab", "2027-01-02"),
            ("domingo", "2027-01-03"),
            ("domingos", "2027-01-03"),
        ] {
            assert_eq!(parsed(input), expected, "{input}");
        }
    }

    #[test]
    fn day_and_month_are_never_in_the_past() {
        assert_eq!(parsed("30/12"), "2026-12-30");
        assert_eq!(parsed("15/1"), "2027-01-15");
        assert_eq!(parsed("1/15"), "2027-01-15");
        assert_eq!(parsed("29/2"), "2028-02-29");
        assert_eq!(parsed("15/1/2030"), "2030-01-15");
    }

    #[test]
    fn rejects_what_it_does_not_understand() {
        for input in [
            "",
            "someday",
            "mar",
            "dom",
            "fridays",
            "frí",
            "2026-02-30",
            "26-12-30",
            "+d",
            "+-1d",
            "31/2",
            "1/2/3/4",
            "15/1/27",
            "+4000000000w",
        ] {
            assert!(parse(input, today()).is_err(), "{input:?} was accepted");
        }
    }
}
