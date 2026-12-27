//! Everything that is printed to the terminal, except the full-screen view.

use std::io::{self, Write};

use anstyle::Style;
use chrono::NaiveDate;
use unicode_width::UnicodeWidthStr;

use crate::lang::Lang;
use crate::store::{Completed, Undone};
use crate::style::{self, BOLD, DIM, PLAIN};
use crate::task::{ProjectSummary, Task};

/// Stands for a missing value, so that columns never look shifted.
const EMPTY: &str = "-";

/// The result of a command, ready to be printed.
#[derive(Debug)]
pub enum Output {
    Tasks(Vec<Task>),
    /// What was done, and the tasks it was done to.
    Changed(&'static str, Vec<Task>),
    Completed(Completed),
    Undone(Option<Undone>),
    Projects(Vec<ProjectSummary>),
}

type Cell = (String, Style);

/// Always a list, even when a command affects a single task.
pub fn json(out: &mut impl Write, output: &Output) -> anyhow::Result<()> {
    let json = match output {
        Output::Tasks(tasks) | Output::Changed(_, tasks) => serde_json::to_string_pretty(tasks)?,
        Output::Completed(completed) => serde_json::to_string_pretty(&completed.tasks)?,
        Output::Undone(undone) => {
            let tasks = undone.as_ref().map_or(&[][..], |undone| &undone.tasks);
            serde_json::to_string_pretty(tasks)?
        }
        Output::Projects(projects) => serde_json::to_string_pretty(projects)?,
    };
    Ok(writeln!(out, "{json}")?)
}

pub fn text(out: &mut impl Write, output: &Output, today: NaiveDate) -> io::Result<()> {
    match output {
        Output::Tasks(tasks) if tasks.is_empty() => writeln!(out, "No tasks found."),
        Output::Tasks(tasks) => {
            let rows: Vec<_> = tasks.iter().map(|task| task_row(task, today)).collect();
            table(
                out,
                ["ID", "", "PRIORITY", "DUE", "PROJECT", "TITLE"],
                &rows,
            )
        }
        Output::Changed(action, tasks) => tasks
            .iter()
            .try_for_each(|task| change(out, action, task, today)),
        Output::Completed(completed) => {
            for task in &completed.tasks {
                change(out, "Completed", task, today)?;
            }
            for task in &completed.next {
                change(out, "Next is", task, today)?;
            }
            Ok(())
        }
        Output::Undone(None) => writeln!(out, "There is nothing to undo."),
        Output::Undone(Some(undone)) => {
            let action = format!("Not {} any more:", undone.action.name());
            let mut tasks = undone.tasks.iter();
            tasks.try_for_each(|task| change(out, &action, task, today))
        }
        Output::Projects(projects) if projects.is_empty() => writeln!(out, "No projects yet."),
        Output::Projects(projects) => {
            let rows: Vec<_> = projects.iter().map(project_row).collect();
            table(out, ["PROJECT", "PENDING", "DONE"], &rows)
        }
    }
}

/// One line that confirms what happened to a task, with all its details.
fn change(out: &mut impl Write, action: &str, task: &Task, today: NaiveDate) -> io::Result<()> {
    let mut details = Vec::new();
    details.extend(task.project.clone());
    details.push(task.priority.to_string());
    if let Some(due) = task.due {
        let time = task.time.map_or(String::new(), |time| format!(" {time}"));
        details.push(format!("due {}{time}", Lang::En.exact_date(due, today)));
    }
    details.extend(task.repeat.map(|repeat| repeat.describe(Lang::En)));
    if !task.tags.is_empty() {
        details.push(task.tags.to_string());
    }

    writeln!(
        out,
        "{action} {BOLD}#{}{BOLD:#} {} {DIM}({}){DIM:#}",
        task.id,
        task.title,
        details.join(", ")
    )
}

fn task_row(task: &Task, today: NaiveDate) -> [Cell; 6] {
    let (mark, tags_style) = if task.is_done() {
        ("✓", DIM)
    } else {
        ("", style::TAGS)
    };
    // Tags follow the title; being in the last column, their codes affect no width.
    let mut title = task.title.clone();
    if !task.tags.is_empty() {
        title += &format!("  {tags_style}{}{tags_style:#}", task.tags);
    }
    if let Some(repeat) = task.repeat {
        title += &format!("  {DIM}{}{DIM:#}", repeat.describe(Lang::En));
    }
    let due = task.due.map(|due| {
        let time = task.time.map_or(String::new(), |time| format!(" {time}"));
        Lang::En.relative_date(due, today) + &time
    });

    let mut row = [
        (task.id.to_string(), DIM),
        (mark.into(), PLAIN),
        (task.priority.to_string(), style::priority(task.priority)),
        optional(due.as_ref(), style::due(task, today)),
        optional(task.project.as_ref(), style::PROJECT),
        (title, PLAIN),
    ];
    if task.is_done() {
        row.iter_mut().for_each(|(_, style)| *style = DIM);
    }
    row
}

fn project_row(project: &ProjectSummary) -> [Cell; 3] {
    [
        optional(project.name.as_ref(), style::PROJECT),
        (project.pending.to_string(), PLAIN),
        (project.done.to_string(), DIM),
    ]
}

fn optional(value: Option<&impl ToString>, style: Style) -> Cell {
    match value {
        Some(value) => (value.to_string(), style),
        None => (EMPTY.into(), DIM),
    }
}

/// Prints aligned columns. The last one is not padded, so long titles wrap freely.
fn table<const N: usize>(
    out: &mut impl Write,
    header: [&str; N],
    rows: &[[Cell; N]],
) -> io::Result<()> {
    let widths: [usize; N] = std::array::from_fn(|column| {
        let cells = rows.iter().map(|row| row[column].0.width());
        cells.fold(header[column].width(), usize::max)
    });

    let header = header.map(|name| (name.to_owned(), DIM));
    for row in std::iter::once(&header).chain(rows) {
        for (column, (text, style)) in row.iter().enumerate() {
            write!(out, "{style}{text}{style:#}")?;
            if column + 1 < N {
                let padding = widths[column] - text.width() + 2;
                write!(out, "{:padding$}", "")?;
            }
        }
        writeln!(out)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_line_up_with_wide_characters() {
        let rows = [
            [("日本".to_owned(), PLAIN), ("a".to_owned(), PLAIN)],
            [("diseño".to_owned(), PLAIN), ("b".to_owned(), PLAIN)],
        ];
        let mut out = Vec::new();
        table(&mut out, ["P", "T"], &rows).unwrap();
        let plain = anstream::adapter::strip_bytes(&out).into_vec();
        assert_eq!(
            String::from_utf8(plain).unwrap(),
            "P       T\n日本    a\ndiseño  b\n"
        );
    }
}
