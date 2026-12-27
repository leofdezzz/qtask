//! Domain types. They know nothing about the database or the terminal layout.

use std::fmt;

use chrono::{DateTime, NaiveDate, Utc};
use clap::ValueEnum;
use serde::Serialize;

use crate::tags::Tags;

/// The field names are also the public format of `--json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Task {
    pub id: i64,
    pub title: String,
    pub project: Option<String>,
    pub priority: Priority,
    pub due: Option<NaiveDate>,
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
}

/// What the user provides to create a task; the store fills in the rest.
#[derive(Debug, Clone)]
pub struct NewTask {
    pub title: String,
    pub project: Option<String>,
    pub priority: Priority,
    pub due: Option<NaiveDate>,
    pub tags: Tags,
}

/// Declared from least to most urgent, so the derived order is meaningful.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, ValueEnum, Serialize)]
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
