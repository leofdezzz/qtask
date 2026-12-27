//! Tasks that come back: every day, every two weeks, every weekday.

use std::fmt;
use std::str::FromStr;

use chrono::{Datelike, Days, Months, NaiveDate, Weekday};
use serde::{Deserialize, Serialize};

use crate::lang::Lang;

/// Written as `1d`, `2w`, `1m`, `1y` or `weekdays`, both in the database and in JSON.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum Repeat {
    Weekdays,
    Every {
        count: u16,
        unit: Unit,
        /// The day of the month when it is not in all of them: `1m31` goes from 31 January to
        /// 28 February and then to 31 March, not to the 28th.
        day: Option<u8>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Day,
    Week,
    Month,
    Year,
}

impl Repeat {
    pub fn every(count: u16, unit: Unit) -> Self {
        Self::Every {
            count: count.max(1),
            unit,
            day: None,
        }
    }

    /// Remembers the day of the month of the first date, if some months lack it.
    pub fn starting(self, due: NaiveDate) -> Self {
        match self {
            Self::Every {
                count,
                unit: unit @ (Unit::Month | Unit::Year),
                day: None,
            } if due.day() > 28 => Self::Every {
                count,
                unit,
                day: Some(due.day() as u8),
            },
            other => other,
        }
    }

    /// The first date after both `due` and `today`: what was missed is not repeated.
    pub fn next(self, due: NaiveDate, today: NaiveDate) -> Option<NaiveDate> {
        let mut next = self.step(due)?;
        while next <= today {
            next = self.step(next)?;
        }
        Some(next)
    }

    fn step(self, from: NaiveDate) -> Option<NaiveDate> {
        match self {
            Self::Weekdays => from
                .iter_days()
                .skip(1)
                .find(|date| !matches!(date.weekday(), Weekday::Sat | Weekday::Sun)),
            Self::Every { count, unit, day } => {
                let count = u32::from(count);
                let months = match unit {
                    Unit::Day => return from.checked_add_days(Days::new(count.into())),
                    Unit::Week => return from.checked_add_days(Days::new(u64::from(count) * 7)),
                    Unit::Month => count,
                    Unit::Year => count * 12,
                };
                let next = from.checked_add_months(Months::new(months))?;
                let Some(day) = day else { return Some(next) };
                (28..=u32::from(day))
                    .rev()
                    .find_map(|day| next.with_day(day))
            }
        }
    }

    /// `every 2 weeks`, which is also how it can be typed.
    pub fn describe(self, lang: Lang) -> String {
        let Self::Every { count, unit, .. } = self else {
            return lang.pick("every weekday", "cada día laborable").to_owned();
        };
        let (one, many) = match unit {
            Unit::Day => lang.pick(("day", "days"), ("día", "días")),
            Unit::Week => lang.pick(("week", "weeks"), ("semana", "semanas")),
            Unit::Month => lang.pick(("month", "months"), ("mes", "meses")),
            Unit::Year => lang.pick(("year", "years"), ("año", "años")),
        };
        let every = lang.pick("every", "cada");
        match count {
            1 => format!("{every} {one}"),
            count => format!("{every} {count} {many}"),
        }
    }
}

impl fmt::Display for Repeat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self::Every { count, unit, day } = self else {
            return f.write_str("weekdays");
        };
        let unit = match unit {
            Unit::Day => 'd',
            Unit::Week => 'w',
            Unit::Month => 'm',
            Unit::Year => 'y',
        };
        write!(f, "{count}{unit}")?;
        day.map_or(Ok(()), |day| write!(f, "{day}"))
    }
}

impl FromStr for Repeat {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let error = || "expected a number and d, w, m or y (2w), or weekdays".to_owned();
        if text == "weekdays" {
            return Ok(Self::Weekdays);
        }
        let split = text.find(|c: char| !c.is_ascii_digit()).ok_or_else(error)?;
        let count: u16 = text[..split].parse().map_err(|_| error())?;
        let mut rest = text[split..].chars();
        let unit = match rest.next() {
            Some('d') => Unit::Day,
            Some('w') => Unit::Week,
            Some('m') => Unit::Month,
            Some('y') => Unit::Year,
            _ => return Err(error()),
        };
        let day = match rest.as_str() {
            "" => None,
            day => Some(
                day.parse()
                    .ok()
                    .filter(|day| (29..=31).contains(day))
                    .ok_or_else(error)?,
            ),
        };
        if !(1..=999).contains(&count) || (day.is_some() && matches!(unit, Unit::Day | Unit::Week))
        {
            return Err(error());
        }
        Ok(Self::Every { count, unit, day })
    }
}

impl TryFrom<String> for Repeat {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        text.parse()
    }
}

impl From<Repeat> for String {
    fn from(repeat: Repeat) -> Self {
        repeat.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn next(repeat: &str, due: &str, today: &str) -> String {
        let repeat: Repeat = repeat.parse().unwrap();
        let due = due.parse().unwrap();
        repeat
            .starting(due)
            .next(due, today.parse().unwrap())
            .unwrap()
            .to_string()
    }

    #[test]
    fn the_next_date_is_never_in_the_past() {
        assert_eq!(next("1d", "2026-12-27", "2026-12-27"), "2026-12-28");
        assert_eq!(next("1w", "2026-12-07", "2026-12-23"), "2026-12-28");
        assert_eq!(next("2w", "2027-01-04", "2026-12-27"), "2027-01-18");
        assert_eq!(next("weekdays", "2027-01-01", "2027-01-01"), "2027-01-04");
    }

    #[test]
    fn months_keep_their_last_day() {
        assert_eq!(next("1m", "2027-01-31", "2027-01-31"), "2027-02-28");
        assert_eq!(next("1m", "2027-01-31", "2027-02-28"), "2027-03-31");
        let repeat = "1m31".parse::<Repeat>().unwrap();
        let february = "2027-02-28".parse().unwrap();
        assert_eq!(
            repeat.next(february, february).unwrap().to_string(),
            "2027-03-31"
        );
        assert_eq!(next("1y", "2028-02-29", "2028-03-01"), "2029-02-28");
    }

    #[test]
    fn text_goes_both_ways() {
        for text in ["1d", "2w", "1m31", "10y", "weekdays"] {
            assert_eq!(text.parse::<Repeat>().unwrap().to_string(), text);
        }
        for text in ["", "d", "0d", "2x", "1w31", "1m99", "every day"] {
            assert!(text.parse::<Repeat>().is_err(), "{text:?} was accepted");
        }
    }
}
