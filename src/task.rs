//! Domain types. They know nothing about the database or the terminal layout.

use std::fmt;
use std::str::FromStr;

use chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime, Timelike, Utc};
use clap::ValueEnum;
use serde::{Deserialize, Serialize};

use crate::repeat::Repeat;
use crate::tags::Tags;

/// The field names are also the public format of `--json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    pub id: i64,
    pub title: String,
    pub project: Option<String>,
    pub priority: Priority,
    pub due: Option<NaiveDate>,
    /// Only with a due date.
    pub time: Option<Time>,
    /// Only with a due date.
    pub repeat: Option<Repeat>,
    pub tags: Tags,
    pub created_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
}

impl Task {
    pub fn is_done(&self) -> bool {
        self.completed_at.is_some()
    }

    pub fn is_overdue(&self, today: NaiveDate) -> bool {
        !self.is_done() && self.due.is_some_and(|due| due < today)
    }

    /// The same task with everything else changed.
    pub fn with(self, new: NewTask) -> Self {
        Self {
            title: new.title,
            project: new.project,
            priority: new.priority,
            due: new.due,
            time: new.time,
            repeat: new.repeat,
            tags: new.tags,
            ..self
        }
    }

    /// The exact moment, for the tasks that have a time.
    pub fn moment(&self) -> Option<NaiveDateTime> {
        Some(self.due?.and_time(self.time?.0))
    }
}

/// What the user provides to create a task; the store fills in the rest.
#[derive(Debug, Clone)]
pub struct NewTask {
    pub title: String,
    pub project: Option<String>,
    pub priority: Priority,
    pub due: Option<NaiveDate>,
    pub time: Option<Time>,
    pub repeat: Option<Repeat>,
    pub tags: Tags,
}

/// A time of day without seconds, written `16:00`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Time(NaiveTime);

impl From<NaiveTime> for Time {
    fn from(time: NaiveTime) -> Self {
        let whole = time.with_second(0).and_then(|time| time.with_nanosecond(0));
        Self(whole.unwrap_or(time))
    }
}

impl FromStr for Time {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        NaiveTime::parse_from_str(text, "%H:%M")
            .map(Self)
            .map_err(|_| "expected a time such as 16:00".into())
    }
}

impl TryFrom<String> for Time {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        text.parse()
    }
}

impl From<Time> for String {
    fn from(time: Time) -> Self {
        time.to_string()
    }
}

impl fmt::Display for Time {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0.format("%H:%M"))
    }
}

/// Declared from least to most urgent, so the derived order is meaningful.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Priority {
    #[value(alias = "l")]
    Low,
    #[value(alias = "m")]
    Medium,
    #[value(alias = "h")]
    High,
}

impl fmt::Display for Priority {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Priority::Low => "low",
            Priority::Medium => "medium",
            Priority::High => "high",
        })
    }
}

/// Which tasks to show. The default matches every task.
#[derive(Debug, Clone, Default)]
pub struct Filter {
    pub project: Option<String>,
    pub priority: Option<Priority>,
    pub done: Option<bool>,
    /// Due that day or before.
    pub due_by: Option<NaiveDate>,
    /// Tags that the task must have, all of them.
    pub tags: Tags,
    /// Words that must all appear in the title, the project or the tags.
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProjectSummary {
    /// `None` groups the tasks that have no project.
    pub name: Option<String>,
    pub pending: u32,
    pub done: u32,
}
