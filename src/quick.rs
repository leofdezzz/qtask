//! A whole task written the way people say it, in English or Spanish:
//! `Call the bank friday at 16:00 @home #money !`.
//!
//! `@project`, `#tag` and `!` count anywhere. Dates, times and repetitions only count at the start
//! or at the end, so that "Prepare the Friday meeting" stays as it is. Quotes protect any word.

use chrono::{Datelike, Days, Months, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, Weekday};
use serde::Serialize;

use crate::date;
use crate::lang::Lang;
use crate::repeat::{Repeat, Unit};
use crate::tags::Tags;
use crate::task::{NewTask, Priority, Task, Time};
use crate::text::{fold, one_line};

/// The longest expression, "la semana que viene" and the like.
const MAX_WORDS: usize = 6;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Quick {
    pub title: String,
    /// `Some(None)` when it says `@-`: no project, not even the default one.
    #[serde(skip)]
    pub project_choice: Option<Option<String>>,
    pub project: Option<String>,
    pub tags: Tags,
    pub priority: Option<Priority>,
    pub due: Option<NaiveDate>,
    pub time: Option<Time>,
    pub repeat: Option<Repeat>,
}

impl Quick {
    /// `None` if there is nothing to do in it.
    pub fn into_task(self, default_project: Option<String>) -> Option<NewTask> {
        (!self.title.is_empty()).then(|| NewTask {
            title: self.title,
            project: self.project_choice.unwrap_or(default_project),
            priority: self.priority.unwrap_or(Priority::Medium),
            due: self.due,
            time: self.time,
            repeat: self.repeat,
            tags: self.tags,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Word(String),
    /// It was between quotes: never interpreted.
    Literal(String),
    Project(Option<String>),
}

pub fn parse(line: &str, now: NaiveDateTime) -> Quick {
    let mut quick = Quick::default();
    let mut words = Vec::new();
    for token in tokens(line) {
        match token {
            Token::Project(project) => quick.project_choice = Some(project),
            Token::Word(word) => {
                if let Some(tag) = as_tag(&word) {
                    quick.tags.insert(tag);
                } else if let Some(priority) = as_priority(&word) {
                    quick.priority = Some(priority);
                } else {
                    words.push(Token::Word(word));
                }
            }
            literal @ Token::Literal(_) => words.push(literal),
        }
    }

    let mut when = When::default();
    while when.take(&mut words, now, End::Last) {}
    while when.take(&mut words, now, End::First) {}
    when.save(&mut quick, now);

    let words: Vec<&str> = words
        .iter()
        .map(|token| match token {
            Token::Word(word) | Token::Literal(word) => word.as_str(),
            Token::Project(_) => "",
        })
        .collect();
    quick.title = one_line(&words.join(" ")).unwrap_or_default();
    quick.project = quick.project_choice.clone().flatten();
    quick
}

/// The line that `parse` would turn into this same task.
pub fn format(task: &Task) -> String {
    // Any moment will do: it only matters which words look like a date.
    let now = NaiveDateTime::default();
    let mut words: Vec<String> = task.title.split(' ').map(protect).collect();
    if parse(&words.join(" "), now).title != task.title {
        // A date at either end. Quoting its outer word is enough to break it.
        let last = words.len() - 1;
        for index in [0, last] {
            if !words[index].starts_with(['"', '\'']) {
                words[index] = quote(&words[index]);
            }
        }
    }

    let mut line = words.join(" ");
    if let Some(project) = &task.project {
        let needs_quotes = project.contains(' ') || project.starts_with(['"', '\'']);
        let project = if needs_quotes {
            quote(project)
        } else {
            project.clone()
        };
        line += &format!(" @{project}");
    }
    if !task.tags.is_empty() {
        line += &format!(" {}", task.tags);
    }
    match task.priority {
        Priority::High => line += " !",
        Priority::Medium => {}
        Priority::Low => line += " !low",
    }
    if let Some(due) = task.due {
        line += &format!(" {due}");
    }
    if let Some(time) = task.time {
        line += &format!(" {time}");
    }
    if let Some(repeat) = task.repeat {
        line += &format!(" {}", repeat.describe(Lang::En));
    }
    line
}

// Words

/// Splits by spaces. Quotes only group words when they are around them, so that
/// `don't` and `5"` can be typed as they are, unlike in a shell.
fn tokens(line: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut rest = line.trim_start();
    while !rest.is_empty() {
        let (is_project, body) = match rest.strip_prefix('@') {
            Some(body) => (true, body),
            None => (false, rest),
        };
        let (word, is_quoted, after) = match quoted(body) {
            Some((word, after)) => (word, true, after),
            None => {
                let end = body.find(char::is_whitespace).unwrap_or(body.len());
                (&body[..end], false, &body[end..])
            }
        };
        let project = is_project.then(|| as_project(word, is_quoted)).flatten();
        tokens.push(match project {
            Some(project) => Token::Project(project),
            None if is_project => Token::Word(format!("@{word}")),
            None if is_quoted => Token::Literal(word.to_owned()),
            None => Token::Word(word.to_owned()),
        });
        rest = after.trim_start();
    }
    tokens
}

/// A quote closes the group only at the end of a word.
fn quoted(text: &str) -> Option<(&str, &str)> {
    let quote = text.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let text = &text[1..];
    let (end, _) = text.match_indices(quote).find(|(index, _)| {
        let next = text[index + 1..].chars().next();
        next.is_none_or(char::is_whitespace)
    })?;
    Some((&text[..end], &text[end + 1..]))
}

fn quote(value: &str) -> String {
    let double = format!("\"{value}\"");
    if quoted(&double) == Some((value, "")) {
        double
    } else {
        format!("'{value}'")
    }
}

/// Quotes a word of a title that would mean something else on its own.
fn protect(word: &str) -> String {
    let means_more = match &tokens(word)[..] {
        [Token::Word(same)] => as_tag(same).is_some() || as_priority(same).is_some(),
        _ => true,
    };
    if means_more || word.starts_with(['"', '\'']) {
        quote(word)
    } else {
        word.to_owned()
    }
}

/// `@api`, `@"my api"`, or `@-` for none.
fn as_project(word: &str, is_quoted: bool) -> Option<Option<String>> {
    if is_quoted {
        return one_line(word).map(Some);
    }
    if word == "-" {
        return Some(None);
    }
    let name = word.trim_end_matches([',', ';', ':']);
    name.starts_with(char::is_alphanumeric)
        .then(|| Some(name.to_owned()))
}

/// `#bug`, but not `#42`, which is an issue.
fn as_tag(word: &str) -> Option<&str> {
    let tag = word.strip_prefix('#')?.trim_end_matches([',', ';', ':']);
    let is_name = tag.starts_with(char::is_alphanumeric) && tag.contains(char::is_alphabetic);
    is_name.then_some(tag)
}

fn as_priority(word: &str) -> Option<Priority> {
    match fold(word.strip_prefix('!')?).as_str() {
        "" | "!" | "!!" | "high" | "h" | "alta" | "urgente" | "urgent" => Some(Priority::High),
        "medium" | "m" | "media" => Some(Priority::Medium),
        "low" | "l" | "baja" => Some(Priority::Low),
        _ => None,
    }
}

// Dates

#[derive(Debug, Clone, Copy)]
enum End {
    First,
    Last,
}

#[derive(Debug, Default)]
struct When {
    date: Option<NaiveDate>,
    time: Option<Time>,
    /// With the first date it falls on.
    repeat: Option<(Repeat, NaiveDate)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phrase {
    Date(NaiveDate),
    Time(Time),
    Moment(NaiveDateTime),
    Repeat(Repeat, NaiveDate),
}

impl When {
    /// Takes the longest expression at one end of the words. At least one word has to remain.
    fn take(&mut self, words: &mut Vec<Token>, now: NaiveDateTime, end: End) -> bool {
        let longest = MAX_WORDS.min(words.len().saturating_sub(1));
        for count in (1..=longest).rev() {
            let range = match end {
                End::First => 0..count,
                End::Last => words.len() - count..words.len(),
            };
            let Some(parts) = folded(&words[range.clone()]) else {
                continue;
            };
            let slice: Vec<&str> = parts.iter().map(String::as_str).collect();
            // "por la mañana" is a part of the day.
            if slice == ["manana"] && range.start > 0 {
                let before = folded_word(&words[range.start - 1]);
                if matches!(before.as_deref(), Some("la" | "esta" | "cada")) {
                    continue;
                }
            }
            // In "turno de medianoche" and "menú de mediodía" the time describes the title.
            if matches!(slice[..], ["mediodia" | "medianoche"])
                && range.start > 0
                && folded_word(&words[range.start - 1]).as_deref() == Some("de")
            {
                continue;
            }
            // Keep the whole title when only a time marker like "at" or "a la" would remain.
            if matches!(range.start, 1 | 2)
                && matches!(slice[..], ["mediodia" | "medianoche" | "midnight"])
                && let Some(all) = folded(words)
            {
                let whole: Vec<_> = all.iter().map(String::as_str).collect();
                if time_phrase(&whole).is_some() {
                    continue;
                }
            }
            if let Some(phrase) = phrase(&slice, now)
                && self.accept(phrase)
            {
                words.drain(range);
                return true;
            }
        }
        false
    }

    /// Each thing can be said once.
    fn accept(&mut self, phrase: Phrase) -> bool {
        match phrase {
            Phrase::Date(date) if self.date.is_none() => self.date = Some(date),
            Phrase::Time(time) if self.time.is_none() => self.time = Some(time),
            Phrase::Moment(moment) if self.date.is_none() && self.time.is_none() => {
                self.date = Some(moment.date());
                self.time = Some(Time::from(moment.time()));
            }
            Phrase::Repeat(repeat, first) if self.repeat.is_none() => {
                self.repeat = Some((repeat, first));
            }
            _ => return false,
        }
        true
    }

    fn save(self, quick: &mut Quick, now: NaiveDateTime) {
        let today = now.date();
        let has_passed = self.time.is_some_and(|time| time <= Time::from(now.time()));
        let due = match (self.date, self.repeat) {
            (Some(date), _) => Some(date),
            (None, Some((repeat, first))) if first == today && has_passed => {
                repeat.next(first, today)
            }
            (None, Some((_, first))) => Some(first),
            (None, None) if self.time.is_none() => None,
            (None, None) if has_passed => today.checked_add_days(Days::new(1)),
            (None, None) => Some(today),
        };
        quick.due = due;
        quick.time = self.time;
        quick.repeat = self
            .repeat
            .zip(due)
            .map(|((repeat, _), due)| repeat.starting(due));
    }
}

fn folded(words: &[Token]) -> Option<Vec<String>> {
    words.iter().map(folded_word).collect()
}

fn folded_word(token: &Token) -> Option<String> {
    match token {
        Token::Word(word) => Some(fold(word.trim_end_matches([',', '.', ';']))),
        Token::Literal(_) | Token::Project(_) => None,
    }
}

fn phrase(words: &[&str], now: NaiveDateTime) -> Option<Phrase> {
    repeat_phrase(words, now.date())
        .or_else(|| time_phrase(words).map(Phrase::Time))
        .or_else(|| moment_phrase(words, now).map(Phrase::Moment))
        .or_else(|| date_phrase(words, now.date()).map(Phrase::Date))
}

/// `every monday`, `cada 2 semanas`, `todos los días`
fn repeat_phrase(words: &[&str], today: NaiveDate) -> Option<Phrase> {
    let rest = match words {
        ["every" | "cada", rest @ ..] => rest,
        ["todos", "los", rest @ ..] | ["todas", "las", rest @ ..] => rest,
        _ => return None,
    };
    let (repeat, first) = match rest {
        ["weekday"] | ["dia", "laborable"] | ["dias", "laborables"] => {
            let is_weekend = matches!(today.weekday(), Weekday::Sat | Weekday::Sun);
            let first = if is_weekend {
                Repeat::Weekdays.next(today, today)?
            } else {
                today
            };
            (Repeat::Weekdays, first)
        }
        [one] if weekday(one).is_some() => {
            let day = weekday(one)?;
            let first = today.iter_days().find(|date| date.weekday() == day)?;
            (Repeat::every(1, Unit::Week), first)
        }
        [one] => (Repeat::every(1, unit(one)?), today),
        [count, many] => (Repeat::every(number(count)?, unit(many)?), today),
        _ => return None,
    };
    Some(Phrase::Repeat(repeat, first))
}

/// `16:00`, `4pm`, `at 4`, `a las 4 y media`, `a las 9 de la mañana`
fn time_phrase(words: &[&str]) -> Option<Time> {
    let (is_marked, words) = match words {
        ["a" | "al", "mediodia"] | ["a", "medianoche"] => (true, &words[1..]),
        ["at", rest @ ..] | ["a", "las" | "la", rest @ ..] | ["sobre", "las", rest @ ..] => {
            (true, rest)
        }
        words => (false, words),
    };
    match words {
        [one] => clock(one, is_marked),
        [hour, half @ ("am" | "pm")] => clock(&format!("{hour}{half}"), true),
        [hour, "y", part] if is_marked => {
            let minutes = match *part {
                "media" => 30,
                "cuarto" => 15,
                other => number(other).filter(|minutes| *minutes < 60)?,
            };
            clock(&format!("{hour}:{minutes:02}"), true)
        }
        [part @ ("half" | "quarter"), "past", hour] => {
            let minutes = if *part == "half" { 30 } else { 15 };
            clock(&format!("{hour}:{minutes:02}"), true)
        }
        [hour, "de", "la", part] if is_marked => {
            let half = match *part {
                "manana" | "madrugada" => "am",
                "tarde" | "noche" => "pm",
                _ => return None,
            };
            clock(&format!("{hour}{half}"), true)
        }
        _ => None,
    }
}

/// A bare number is a time only after "at"; from 1 to 7 it means the afternoon.
fn clock(text: &str, is_marked: bool) -> Option<Time> {
    if text == "mediodia" || (is_marked && text == "noon") {
        return NaiveTime::from_hms_opt(12, 0, 0).map(Time::from);
    }
    if matches!(text, "medianoche" | "midnight") {
        return Some(Time::from(NaiveTime::MIN));
    }
    let (text, half) = match (text.strip_suffix("am"), text.strip_suffix("pm")) {
        (Some(text), _) => (text, Some(false)),
        (_, Some(text)) => (text, Some(true)),
        _ => (text, None),
    };
    let (hour, minute, is_clear) = if let Some((hour, minute)) = text.split_once(':') {
        if minute.len() != 2 {
            return None;
        }
        (hour, minute.parse().ok()?, true)
    } else if let Some(hour) = text.strip_suffix('h') {
        (hour, 0, true)
    } else {
        (text, 0, half.is_some())
    };
    let hour: u32 = hour.parse().ok()?;
    let hour = match half {
        Some(_) if !(1..=12).contains(&hour) => return None,
        Some(is_pm) => hour % 12 + if is_pm { 12 } else { 0 },
        None if is_clear && (!is_marked || !(1..=7).contains(&hour) || text.starts_with('0')) => {
            hour
        }
        None if is_marked && (1..=7).contains(&hour) => hour + 12,
        None if is_marked => hour,
        None => return None,
    };
    NaiveTime::from_hms_opt(hour, minute, 0).map(Time::from)
}

/// `in 20 minutes`, `en 2 horas`
fn moment_phrase(words: &[&str], now: NaiveDateTime) -> Option<NaiveDateTime> {
    let (["in" | "en", count, unit] | ["dentro", "de", count, unit]) = words else {
        return None;
    };
    let count = i64::from(number(count)?);
    let minutes = match *unit {
        "min" | "minute" | "minutes" | "minuto" | "minutos" => count,
        "h" | "hour" | "hours" | "hora" | "horas" => count * 60,
        _ => return None,
    };
    now.checked_add_signed(TimeDelta::minutes(minutes))
}

fn date_phrase(words: &[&str], today: NaiveDate) -> Option<NaiveDate> {
    let (is_marked, words) = match words {
        ["due", "on" | "by", rest @ ..]
        | ["para" | "antes", "el" | "del", rest @ ..]
        | ["on" | "by" | "due" | "for" | "el" | "para", rest @ ..]
            if !rest.is_empty() =>
        {
            (true, rest)
        }
        words => (false, words),
    };
    let in_days = |days: u64| today.checked_add_days(Days::new(days));
    let next = |day: Weekday| {
        let mut days = today.iter_days().skip(1);
        days.find(|date| date.weekday() == day)
    };
    match words {
        ["today" | "hoy"] => Some(today),
        ["tomorrow" | "manana"] => in_days(1),
        ["day", "after", "tomorrow"] | ["pasado", "manana"] => in_days(2),
        ["next" | "this" | "proximo" | "este", day]
        | [day, "que", "viene"]
        | [day, "proximo"]
        | [day]
            if weekday(day).is_some() =>
        {
            next(weekday(day)?)
        }
        ["next", "week"]
        | ["proxima", "semana"]
        | ["la", "proxima", "semana"]
        | ["semana", "que", "viene"]
        | ["la", "semana", "que", "viene"] => next(Weekday::Mon),
        ["next", "month"] | ["proximo", "mes"] | ["mes", "que", "viene"] => {
            today.with_day(1)?.checked_add_months(Months::new(1))
        }
        ["this" | "the", "weekend"]
        | ["finde"]
        | ["este", "finde"]
        | ["fin", "de", "semana"]
        | ["este", "fin", "de", "semana"] => match today.weekday() {
            Weekday::Sat => Some(today),
            _ => next(Weekday::Sat),
        },
        ["end", "of", "month"]
        | ["end", "of", "the", "month"]
        | ["fin", "de", "mes"]
        | ["a", "fin" | "final" | "finales", "de", "mes"] => today
            .with_day(1)?
            .checked_add_months(Months::new(1))?
            .pred_opt(),
        ["in" | "en", count, unit_name] | ["dentro", "de", count, unit_name] => {
            let count = u32::from(number(count)?);
            match unit(unit_name)? {
                Unit::Day => in_days(count.into()),
                Unit::Week => in_days(u64::from(count) * 7),
                Unit::Month => today.checked_add_months(Months::new(count)),
                Unit::Year => today.checked_add_months(Months::new(count * 12)),
            }
        }
        [day, "de", name, "de", year] => day_month(day, name, Some(year), today),
        [day, "de", name] => day_month(day, name, None, today),
        [first, second, year] => day_month(first, second, Some(year), today)
            .or_else(|| day_month(second, first, Some(year), today)),
        [first, second] => {
            day_month(first, second, None, today).or_else(|| day_month(second, first, None, today))
        }
        // `3/4` alone is more often a fraction than a date.
        [one] if one.contains('/') => is_marked.then(|| date::parse_slashes(one, today)).flatten(),
        [one] if one.starts_with('+') || one.len() == 10 => date::parse(one, today).ok(),
        _ => None,
    }
}

/// `15 january`, `jan 15th`: this year, or the next one if it has already passed.
fn day_month(day: &str, name: &str, year: Option<&str>, today: NaiveDate) -> Option<NaiveDate> {
    let digits = ["st", "nd", "rd", "th"]
        .iter()
        .find_map(|suffix| day.strip_suffix(suffix))
        .unwrap_or(day);
    let day = digits.parse().ok()?;
    let month = month(name)?;
    match year {
        Some(year) => {
            let year = year
                .parse()
                .ok()
                .filter(|year| (1000..=9999).contains(year))?;
            NaiveDate::from_ymd_opt(year, month, day)
        }
        None => date::this_or_next_year(month, day, today),
    }
}

/// Without "mar", "sat", "sun" or "dom", which are also ordinary words.
fn weekday(word: &str) -> Option<Weekday> {
    Some(match word {
        "monday" | "mondays" | "mon" => Weekday::Mon,
        "tuesday" | "tuesdays" | "tue" => Weekday::Tue,
        "wednesday" | "wednesdays" | "wed" => Weekday::Wed,
        "thursday" | "thursdays" | "thu" => Weekday::Thu,
        "friday" | "fridays" | "fri" => Weekday::Fri,
        "saturday" | "saturdays" => Weekday::Sat,
        "sunday" | "sundays" => Weekday::Sun,
        _ => return date::spanish_weekday(word),
    })
}

fn month(word: &str) -> Option<u32> {
    const NAMES: [[&str; 4]; 12] = [
        ["january", "jan", "enero", "ene"],
        ["february", "feb", "febrero", "feb"],
        ["march", "mar", "marzo", "mar"],
        ["april", "apr", "abril", "abr"],
        ["may", "may", "mayo", "may"],
        ["june", "jun", "junio", "jun"],
        ["july", "jul", "julio", "jul"],
        ["august", "aug", "agosto", "ago"],
        ["september", "sep", "septiembre", "sept"],
        ["october", "oct", "octubre", "oct"],
        ["november", "nov", "noviembre", "nov"],
        ["december", "dec", "diciembre", "dic"],
    ];
    let index = NAMES.iter().position(|names| names.contains(&word))?;
    Some(index as u32 + 1)
}

fn unit(word: &str) -> Option<Unit> {
    Some(match word {
        "day" | "days" | "dia" | "dias" => Unit::Day,
        "week" | "weeks" | "semana" | "semanas" => Unit::Week,
        "month" | "months" | "mes" | "meses" => Unit::Month,
        "year" | "years" | "ano" | "anos" => Unit::Year,
        _ => return None,
    })
}

fn number(word: &str) -> Option<u16> {
    Some(match word {
        "a" | "an" | "one" | "un" | "una" => 1,
        "two" | "dos" => 2,
        "three" | "tres" => 3,
        "four" | "cuatro" => 4,
        "five" | "cinco" => 5,
        "six" | "seis" => 6,
        "seven" | "siete" => 7,
        "eight" | "ocho" => 8,
        "nine" | "nueve" => 9,
        "ten" | "diez" => 10,
        digits => digits
            .parse()
            .ok()
            .filter(|number| (1..=999).contains(number))?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sunday 27 December 2026, 14:30.
    fn now() -> NaiveDateTime {
        "2026-12-27T14:30:00".parse().unwrap()
    }

    /// `title | due time repeat`, to compare at a glance.
    fn read(line: &str) -> String {
        let quick = parse(line, now());
        let mut when = Vec::new();
        when.extend(quick.due.map(|due| due.to_string()));
        when.extend(quick.time.map(|time| time.to_string()));
        when.extend(quick.repeat.map(|repeat| repeat.to_string()));
        format!("{} | {}", quick.title, when.join(" "))
    }

    #[test]
    fn reads_everything_at_once() {
        let quick = parse("Call the bank friday at 16:00 @home #money !", now());
        assert_eq!(quick.title, "Call the bank");
        assert_eq!(quick.project.as_deref(), Some("home"));
        assert_eq!(quick.tags.to_string(), "#money");
        assert_eq!(quick.priority, Some(Priority::High));
        assert_eq!(quick.due.unwrap().to_string(), "2027-01-01");
        assert_eq!(quick.time.unwrap().to_string(), "16:00");
    }

    #[test]
    fn dates_in_both_languages() {
        for (line, expected) in [
            ("Buy bread today", "Buy bread | 2026-12-27"),
            ("Comprar pan mañana", "Comprar pan | 2026-12-28"),
            ("Mañana comprar pan", "comprar pan | 2026-12-28"),
            ("Comprar pan pasado mañana", "Comprar pan | 2026-12-29"),
            ("Llamar al banco el viernes", "Llamar al banco | 2027-01-01"),
            (
                "Llamar a Ana el lunes que viene",
                "Llamar a Ana | 2026-12-28",
            ),
            ("Pay rent next friday", "Pay rent | 2027-01-01"),
            ("Informe para la semana que viene", "Informe | 2026-12-28"),
            ("Report due next week", "Report | 2026-12-28"),
            ("Ship it in 3 days", "Ship it | 2026-12-30"),
            ("Revisar en dos semanas", "Revisar | 2027-01-10"),
            ("Renew on jan 15th", "Renew | 2027-01-15"),
            ("Renovar el 15 de enero", "Renovar | 2027-01-15"),
            ("Renovar 15 de marzo de 2028", "Renovar | 2028-03-15"),
            ("Renovar el 15/1", "Renovar | 2027-01-15"),
            ("Pagar a fin de mes", "Pagar | 2026-12-31"),
            ("Montar la mesa este finde", "Montar la mesa | 2027-01-02"),
            ("Deploy +3d", "Deploy | 2026-12-30"),
            ("Deploy 2027-02-01", "Deploy | 2027-02-01"),
        ] {
            assert_eq!(read(line), expected, "{line}");
        }
    }

    #[test]
    fn times_and_the_day_they_imply() {
        for (line, expected) in [
            ("Meeting at 16:00", "Meeting | 2026-12-27 16:00"),
            ("Meeting 9:15", "Meeting | 2026-12-28 09:15"),
            ("Meeting tomorrow at 4", "Meeting | 2026-12-28 16:00"),
            ("Meeting 4:30pm", "Meeting | 2026-12-27 16:30"),
            ("Reunión mañana a las 10", "Reunión | 2026-12-28 10:00"),
            ("Reunión a las 5 y media", "Reunión | 2026-12-27 17:30"),
            ("Meeting at half past 4", "Meeting | 2026-12-27 16:30"),
            (
                "Meeting tomorrow at quarter past 9",
                "Meeting | 2026-12-28 09:15",
            ),
            ("Meeting quarter past 4", "Meeting | 2026-12-27 16:15"),
            ("Meeting half past 8", "Meeting | 2026-12-28 08:30"),
            (
                "Vuelo el jueves a las 7 de la mañana",
                "Vuelo | 2026-12-31 07:00",
            ),
            ("Mañana reunión 12:00", "reunión | 2026-12-28 12:00"),
            (
                "Sacar el pan en 20 minutos",
                "Sacar el pan | 2026-12-27 14:50",
            ),
            ("Call back in 2 hours", "Call back | 2026-12-27 16:30"),
        ] {
            assert_eq!(read(line), expected, "{line}");
        }
    }

    #[test]
    fn noon_and_midnight_in_both_languages() {
        for (line, expected) in [
            ("Comida a mediodía", "Comida | 2026-12-28 12:00"),
            ("Comida al mediodía", "Comida | 2026-12-28 12:00"),
            ("Comida mediodía", "Comida | 2026-12-28 12:00"),
            ("AL MEDIODIA comer hoy", "comer | 2026-12-27 12:00"),
            ("Lunch at noon", "Lunch | 2026-12-28 12:00"),
            ("Cena a medianoche", "Cena | 2026-12-28 00:00"),
            ("Reunión a la medianoche", "Reunión | 2026-12-28 00:00"),
            ("Comida a las mediodía", "Comida | 2026-12-28 12:00"),
            ("Sobre las medianoche salir", "salir | 2026-12-28 00:00"),
            ("Cena medianoche", "Cena | 2026-12-28 00:00"),
            ("Deploy at midnight", "Deploy | 2026-12-28 00:00"),
            ("Deploy midnight", "Deploy | 2026-12-28 00:00"),
            ("Deploy today at MIDNIGHT", "Deploy | 2026-12-27 00:00"),
            ("Cena 2027-01-03 a medianoche", "Cena | 2027-01-03 00:00"),
            (
                "Turno de medianoche 2028-02-29",
                "Turno de medianoche | 2028-02-29",
            ),
        ] {
            assert_eq!(read(line), expected, "{line}");
        }
    }

    #[test]
    fn repetitions_start_on_their_first_day() {
        for (line, expected) in [
            ("Water plants every day", "Water plants | 2026-12-27 1d"),
            (
                "Pastilla cada día a las 9:00",
                "Pastilla | 2026-12-28 09:00 1d",
            ),
            ("Basura todos los lunes", "Basura | 2026-12-28 1w"),
            (
                "Standup every weekday at 9:30",
                "Standup | 2026-12-28 09:30 weekdays",
            ),
            (
                "Copia de seguridad cada 2 semanas",
                "Copia de seguridad | 2026-12-27 2w",
            ),
            (
                "Alquiler cada mes el 31 de enero",
                "Alquiler | 2027-01-31 1m31",
            ),
        ] {
            assert_eq!(read(line), expected, "{line}");
        }
    }

    #[test]
    fn ordinary_words_are_left_alone() {
        for title in [
            "Prepare the Friday meeting",
            "Watch the midnight show",
            "Edit MidnightBlue",
            "Revisar mediodías",
            "Turno de medianoche",
            "Menú de mediodía",
            "Menú DE MEDIODIA",
            "Cambiar a 4",
            "Llegar al 5",
            "midnight",
            "at midnight",
            "a medianoche",
            "a mediodía",
            "al mediodía",
            "a la medianoche",
            "a las mediodía",
            "sobre las medianoche",
            "A LA MIDNIGHT",
            "Ir a ver el mar",
            "Fix the DOM",
            "We sat",
            "See the sun",
            "Correr por la mañana",
            "Finish part 1/2",
            "Read 1984",
            "Preparar la daily",
            "Close issue #42",
            "Escribir @ y # sueltos",
            "Version 2:1",
            "tomorrow",
        ] {
            assert_eq!(read(title), format!("{title} | "));
        }
        assert_eq!(read("Watch \"Midnight\""), "Watch Midnight | ");
        assert_eq!(read("Watch \"Black Friday\""), "Watch Black Friday | ");
    }

    #[test]
    fn projects_can_have_spaces_or_be_none() {
        assert_eq!(parse("a @\"my api\" b", now()).project.unwrap(), "my api");
        let none = parse("a @-", now()).into_task(Some("default".into()));
        assert_eq!(none.unwrap().project, None);
        let default = parse("a", now()).into_task(Some("default".into()));
        assert_eq!(default.unwrap().project.unwrap(), "default");
        assert!(parse("  ", now()).into_task(None).is_none());
    }

    #[test]
    fn formatting_and_parsing_a_task_gives_it_back() {
        let task = |title: &str| Task {
            id: 1,
            title: title.into(),
            project: None,
            priority: Priority::Medium,
            due: None,
            time: None,
            repeat: None,
            tags: Default::default(),
            created_at: Default::default(),
            completed_at: None,
        };
        let full = Task {
            project: Some("my api".into()),
            priority: Priority::High,
            due: "2027-01-31".parse().ok(),
            time: "16:00".parse().ok(),
            repeat: "1m31".parse().ok(),
            tags: ["bug", "ui"].into_iter().collect(),
            ..task("Fix login")
        };
        let low = Task {
            priority: Priority::Low,
            ..task("Later")
        };
        let mut tasks = vec![full, low];
        for title in [
            "Fix #12",
            "Mail @ana about #bug !",
            "Buy on Black Friday",
            "Tomorrow never dies",
            "Meeting at 16:00 every day",
            "friday",
            "don't \"quote\" me",
            "\"it's\" fine",
            "remove --force and -x",
            "\" ' \"\"",
        ] {
            tasks.push(task(title));
        }

        for expected in tasks {
            let line = format(&expected);
            let parsed = parse(&line, now()).into_task(None).unwrap();
            assert_eq!(parsed.title, expected.title, "{line}");
            assert_eq!(parsed.project, expected.project, "{line}");
            assert_eq!(parsed.priority, expected.priority, "{line}");
            assert_eq!(parsed.due, expected.due, "{line}");
            assert_eq!(parsed.time, expected.time, "{line}");
            assert_eq!(parsed.repeat, expected.repeat, "{line}");
            assert_eq!(parsed.tags, expected.tags, "{line}");
        }
    }
}
