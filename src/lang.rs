//! The two languages of the screens. Commands and `--json` are always in English.

use chrono::{Datelike, NaiveDate, Weekday};

use crate::task::Task;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Lang {
    #[default]
    En,
    Es,
}

impl Lang {
    /// `en`, `es`, or anything else to follow the system.
    pub fn new(setting: &str) -> Self {
        match setting {
            "en" => Self::En,
            "es" => Self::Es,
            _ => match sys_locale::get_locale() {
                Some(locale) if locale.starts_with("es") => Self::Es,
                _ => Self::En,
            },
        }
    }

    pub fn code(self) -> &'static str {
        self.pick("en", "es")
    }

    pub fn pick<T>(self, en: T, es: T) -> T {
        match self {
            Self::En => en,
            Self::Es => es,
        }
    }

    /// `Fri`, `vie`
    pub fn short_day(self, day: Weekday) -> &'static str {
        const EN: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
        const ES: [&str; 7] = ["lun", "mar", "mié", "jue", "vie", "sáb", "dom"];
        self.pick(EN, ES)[day.num_days_from_monday() as usize]
    }

    /// `Sunday, 27 December`, `Domingo, 27 de diciembre`
    pub fn long_date(self, date: NaiveDate) -> String {
        const DAYS_EN: [&str; 7] = [
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday",
            "Sunday",
        ];
        const DAYS_ES: [&str; 7] = [
            "Lunes",
            "Martes",
            "Miércoles",
            "Jueves",
            "Viernes",
            "Sábado",
            "Domingo",
        ];
        const MONTHS_EN: [&str; 12] = [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ];
        const MONTHS_ES: [&str; 12] = [
            "enero",
            "febrero",
            "marzo",
            "abril",
            "mayo",
            "junio",
            "julio",
            "agosto",
            "septiembre",
            "octubre",
            "noviembre",
            "diciembre",
        ];
        let weekday = date.weekday().num_days_from_monday() as usize;
        let month = date.month0() as usize;
        match self {
            Self::En => format!("{}, {} {}", DAYS_EN[weekday], date.day(), MONTHS_EN[month]),
            Self::Es => format!(
                "{}, {} de {}",
                DAYS_ES[weekday],
                date.day(),
                MONTHS_ES[month]
            ),
        }
    }

    /// `Fri 15 Jan`, with the year when it is not this one.
    pub fn exact_date(self, date: NaiveDate, today: NaiveDate) -> String {
        let day = self.short_day(date.weekday());
        let month = self.short_month(date);
        let mut text = format!("{day} {} {month}", date.day());
        if date.year() != today.year() {
            text += &format!(" {}", date.year());
        }
        text
    }

    /// The moment of a task in a narrow column: `16:00`, `tomorrow`, `Fri 16:00`, `15 Jan`.
    /// Empty when the group already says it.
    pub fn when(self, task: &Task, today: NaiveDate) -> String {
        let Some(due) = task.due else {
            return String::new();
        };
        let days = (due - today).num_days();
        match (days, task.time) {
            (0, time) => time.map_or(String::new(), |time| time.to_string()),
            (1, None) => self.pick("tomorrow", "mañana").to_owned(),
            (1..7, Some(time)) => format!("{} {time}", self.short_day(due.weekday())),
            (2..7, None) => self.short_day(due.weekday()).to_owned(),
            _ => format!("{} {}", due.day(), self.short_month(due)),
        }
    }

    fn short_month(self, date: NaiveDate) -> &'static str {
        const EN: [&str; 12] = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        const ES: [&str; 12] = [
            "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic",
        ];
        self.pick(EN, ES)[date.month0() as usize]
    }

    /// How far a date is, in the fewest words: `3 days late`, `today`, `Fri`, `15 Jan`.
    pub fn relative_date(self, date: NaiveDate, today: NaiveDate) -> String {
        match (date - today).num_days() {
            -1 => self.pick("1 day late", "atrasada 1 día").to_owned(),
            days @ ..-1 => {
                let days = -days;
                self.pick(format!("{days} days late"), format!("atrasada {days} días"))
            }
            0 => self.pick("today", "hoy").to_owned(),
            1 => self.pick("tomorrow", "mañana").to_owned(),
            2..7 => self.short_day(date.weekday()).to_owned(),
            _ => {
                let month = self.short_month(date);
                if date.year() == today.year() || (date - today).num_days() < 180 {
                    format!("{} {month}", date.day())
                } else {
                    format!("{} {month} {}", date.day(), date.year())
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_relative_to_today() {
        let today: NaiveDate = "2026-12-27".parse().unwrap();
        let relative = |lang: Lang, date: &str| lang.relative_date(date.parse().unwrap(), today);
        assert_eq!(relative(Lang::En, "2026-12-24"), "3 days late");
        assert_eq!(relative(Lang::Es, "2026-12-26"), "atrasada 1 día");
        assert_eq!(relative(Lang::Es, "2026-12-28"), "mañana");
        assert_eq!(relative(Lang::En, "2027-01-01"), "Fri");
        assert_eq!(relative(Lang::Es, "2027-01-15"), "15 ene");
        assert_eq!(relative(Lang::En, "2028-01-15"), "15 Jan 2028");
    }
}
