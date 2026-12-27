//! Colors with a meaning, shared by the plain output and the full-screen view.

use anstyle::{AnsiColor, Style};
use chrono::NaiveDate;

use crate::task::{Priority, Task};

pub const PLAIN: Style = Style::new();
pub const BOLD: Style = Style::new().bold();
pub const DIM: Style = Style::new().dimmed();
pub const PROJECT: Style = AnsiColor::Cyan.on_default();
pub const TAGS: Style = AnsiColor::Magenta.on_default();
pub const ERROR: Style = AnsiColor::Red.on_default().bold();
const WARNING: Style = AnsiColor::Yellow.on_default();

pub fn priority(priority: Priority) -> Style {
    match priority {
        Priority::High => ERROR,
        Priority::Medium => WARNING,
        Priority::Low => DIM,
    }
}

pub fn due(task: &Task, today: NaiveDate) -> Style {
    if task.is_overdue(today) {
        ERROR
    } else if task.due == Some(today) {
        WARNING
    } else {
        PLAIN
    }
}
