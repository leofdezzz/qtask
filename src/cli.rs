//! Command-line definition: what can be typed and how each value is validated.

use std::path::PathBuf;

use chrono::{Local, NaiveDate};
use clap::{ArgGroup, Args, Parser, Subcommand, ValueEnum};
use clap_complete::Shell;

use crate::tags::Tags;
use crate::task::{Filter, NewTask, Priority};
use crate::{date, repo, text};

/// A fast task manager for developers who live in the terminal.
///
/// Run without a command to list the pending tasks.
#[derive(Debug, Parser)]
#[command(version)]
pub struct Cli {
    /// Database file [default: qtask/qtask.db in the user data folder]
    #[arg(long, global = true, env = "QTASK_DB", value_name = "FILE")]
    pub db: Option<PathBuf>,

    /// Print the result as JSON, for scripts
    #[arg(long, global = true)]
    pub json: bool,

    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Add a task
    Add(AddArgs),
    /// List tasks, only the pending ones by default
    #[command(visible_alias = "ls")]
    List(FilterArgs),
    /// Search in titles, projects and tags, including completed tasks
    Search(SearchArgs),
    /// Mark tasks as completed
    Done(Ids),
    /// Mark completed tasks as pending again
    Reopen(Ids),
    /// Change a task
    Edit(EditArgs),
    /// Delete tasks permanently
    Rm(Ids),
    /// Show every project and its number of tasks
    Projects,
    /// Manage the tasks in a full-screen view
    Ui(FilterArgs),
    /// Print the completion script for a shell
    Completions {
        #[arg(value_enum)]
        shell: Shell,
    },
}

#[derive(Debug, Args)]
pub struct AddArgs {
    /// What needs to be done; quotes are optional
    #[arg(required = true, value_parser = parse_text)]
    pub title: Vec<String>,

    /// Project it belongs to [default: the current git repository]
    #[arg(short, long, value_parser = parse_project)]
    pub project: Option<String>,

    /// Leave it without a project, even inside a git repository
    #[arg(long, conflicts_with = "project")]
    pub no_project: bool,

    /// How urgent it is
    #[arg(short = 'P', long, value_enum, default_value_t = Priority::Medium)]
    pub priority: Priority,

    /// Due date: YYYY-MM-DD, today, tomorrow, fri, +3d, +2w
    #[arg(short, long, value_name = "DATE", value_parser = parse_due)]
    pub due: Option<NaiveDate>,

    /// Tags, separated by commas
    #[arg(short, long = "tag", value_name = "TAG", value_delimiter = ',', value_parser = parse_tag)]
    pub tags: Vec<String>,
}

impl AddArgs {
    pub fn into_task(self, default_project: Option<String>) -> NewTask {
        NewTask {
            title: self.title.join(" "),
            project: self
                .project
                .or(default_project)
                .filter(|_| !self.no_project),
            priority: self.priority,
            due: self.due,
            tags: self.tags.iter().collect(),
        }
    }
}

#[derive(Debug, Default, Args)]
pub struct FilterArgs {
    /// Only tasks from this project; `.` is the current git repository
    #[arg(short, long, value_parser = parse_project)]
    pub project: Option<String>,

    /// Only tasks with this priority
    #[arg(short = 'P', long, value_enum)]
    pub priority: Option<Priority>,

    /// Only tasks with this status
    #[arg(short, long, value_enum)]
    pub status: Option<StatusFilter>,

    /// Only tasks with all these tags, separated by commas
    #[arg(short, long = "tag", value_name = "TAG", value_delimiter = ',', value_parser = parse_tag)]
    pub tags: Vec<String>,
}

impl FilterArgs {
    pub fn into_filter(self, default_status: StatusFilter) -> Filter {
        Filter {
            project: self.project,
            priority: self.priority,
            done: match self.status.unwrap_or(default_status) {
                StatusFilter::Pending => Some(false),
                StatusFilter::Done => Some(true),
                StatusFilter::All => None,
            },
            tags: self.tags.iter().collect::<Tags>(),
            text: String::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum StatusFilter {
    Pending,
    Done,
    All,
}

#[derive(Debug, Args)]
pub struct SearchArgs {
    /// Words to look for, ignoring case and accents; all of them must match
    #[arg(required = true, value_parser = parse_text)]
    pub words: Vec<String>,

    #[command(flatten)]
    pub filter: FilterArgs,
}

#[derive(Debug, Args)]
pub struct Ids {
    /// Task ids, as shown by `qtask list`
    #[arg(required = true, value_name = "ID")]
    pub ids: Vec<i64>,
}

/// `qtask edit` needs at least one of these.
const EDITABLE: [&str; 8] = [
    "title",
    "project",
    "no_project",
    "priority",
    "due",
    "no_due",
    "tags",
    "untag",
];

#[derive(Debug, Args)]
#[command(group(ArgGroup::new("changes").required(true).multiple(true).args(EDITABLE)))]
pub struct EditArgs {
    /// Task id, as shown by `qtask list`
    pub id: i64,

    /// New title
    #[arg(long, value_parser = parse_text)]
    pub title: Option<String>,

    /// Move to another project; `.` is the current git repository
    #[arg(short, long, value_parser = parse_project)]
    pub project: Option<String>,

    /// Take it out of its project
    #[arg(long, conflicts_with = "project")]
    pub no_project: bool,

    /// New priority
    #[arg(short = 'P', long, value_enum)]
    pub priority: Option<Priority>,

    /// New due date: YYYY-MM-DD, today, tomorrow, fri, +3d, +2w
    #[arg(short, long, value_name = "DATE", value_parser = parse_due)]
    pub due: Option<NaiveDate>,

    /// Remove the due date
    #[arg(long, conflicts_with = "due")]
    pub no_due: bool,

    /// Tags to add, separated by commas
    #[arg(short, long = "tag", value_name = "TAG", value_delimiter = ',', value_parser = parse_tag)]
    pub tags: Vec<String>,

    /// Tags to remove, separated by commas
    #[arg(long, value_name = "TAG", value_delimiter = ',', value_parser = parse_tag)]
    pub untag: Vec<String>,
}

fn parse_text(input: &str) -> Result<String, String> {
    text::one_line(input).ok_or_else(|| "it cannot be empty".into())
}

fn parse_project(input: &str) -> Result<String, String> {
    if input == "." {
        return repo::current_project().ok_or_else(|| "this is not a git repository".into());
    }
    parse_text(input)
}

/// Accepts `bug` and `#bug`.
fn parse_tag(input: &str) -> Result<String, String> {
    let tag = parse_text(input.trim().trim_start_matches('#'))?;
    if tag.contains(' ') {
        return Err("a tag cannot contain spaces".into());
    }
    Ok(tag)
}

fn parse_due(input: &str) -> Result<NaiveDate, String> {
    date::parse(input, Local::now().date_naive())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn definition_is_consistent() {
        Cli::command().debug_assert();
    }

    #[test]
    fn tags_are_single_words_with_an_optional_hash() {
        assert_eq!(parse_tag("#bug").unwrap(), "bug");
        assert!(parse_tag("two words").is_err());
        assert!(parse_tag("#").is_err());
    }
}
