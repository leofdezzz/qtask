//! Command-line definition: what can be typed and how each value is validated.

use std::path::PathBuf;

use chrono::{Local, NaiveDate, NaiveDateTime};
use clap::{ArgGroup, Args, Parser, Subcommand, ValueEnum};
use clap_complete::Shell;

use crate::quick::{self, Quick};
use crate::repeat::Repeat;
use crate::tags::Tags;
use crate::task::{Filter, NewTask, Priority, Time};
use crate::{date, repo, text};

/// Tasks, focus and your PC's health on the screen next to you.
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
    /// Add a task, written as you would say it: qtask add Call the bank friday at 16:00
    Add(AddArgs),
    /// List tasks, only the pending ones by default
    #[command(visible_alias = "ls")]
    List(FilterArgs),
    /// List what is due today or late
    Today,
    /// Search in titles, projects and tags, including completed tasks
    Search(SearchArgs),
    /// Mark tasks as completed
    Done(Ids),
    /// Mark completed tasks as pending again
    Reopen(Ids),
    /// Change a task
    Edit(EditArgs),
    /// Delete tasks
    Rm(Ids),
    /// Revert the last change; run it again to go further back
    Undo,
    /// Show every project and its number of tasks
    Projects,
    /// Manage the tasks in a full-screen view
    Ui(FilterArgs),
    /// Open the panel for a second screen: clock, tasks, focus, and how your PC is doing
    Panel,
    /// Open qtask in the browser
    Web(WebArgs),
    /// Send the state of this machine to a panel in another one
    Connect(ConnectArgs),
    /// Print the completion script for a shell
    Completions {
        #[arg(value_enum)]
        shell: Shell,
    },
}

#[derive(Debug, Args)]
pub struct WebArgs {
    /// Port to use [default: any that is free]
    #[arg(long)]
    pub port: Option<u16>,

    /// Let the other devices of the network in, with the key of the address
    #[arg(long)]
    pub lan: bool,

    /// Only print the address
    #[arg(long)]
    pub no_open: bool,
}

#[derive(Debug, Args)]
pub struct ConnectArgs {
    /// Address of the panel, between quotes; it is remembered for the next time
    pub address: Option<String>,

    /// Run in the background, now and after every login
    #[arg(long, conflicts_with = "uninstall")]
    pub install: bool,

    /// Stop running in the background
    #[arg(long, conflicts_with = "address")]
    pub uninstall: bool,
}

#[derive(Debug, Args)]
pub struct AddArgs {
    /// What needs to be done, with its date and details; `-` reads one task per line
    ///
    /// It understands dates and times at the start or the end (tomorrow, on friday at 16:00, in 3
    /// days, every monday), in English and Spanish, and @project, #tag and ! for high priority.
    /// Most shells need quotes around # and !.
    #[arg(required = true, value_parser = parse_text)]
    pub title: Vec<String>,

    /// Project it belongs to [default: the current git repository]
    #[arg(short, long, value_parser = parse_project)]
    pub project: Option<String>,

    /// Leave it without a project, even inside a git repository
    #[arg(long, conflicts_with = "project")]
    pub no_project: bool,

    /// How urgent it is [default: medium]
    #[arg(short = 'P', long, value_enum)]
    pub priority: Option<Priority>,

    /// Due date: YYYY-MM-DD, 15/1, today, tomorrow, fri, viernes, +3d, +2w
    #[arg(short, long, value_name = "DATE", value_parser = parse_due)]
    pub due: Option<NaiveDate>,

    /// Time of the day, such as 16:00
    #[arg(long, value_name = "TIME")]
    pub time: Option<Time>,

    /// Come back after completing it: 1d, 2w, 1m, 1y or weekdays
    #[arg(long, value_name = "PERIOD")]
    pub repeat: Option<Repeat>,

    /// Take the title as it is, without looking for dates or @, # and !
    #[arg(long)]
    pub raw: bool,

    /// Tags, separated by commas
    #[arg(short, long = "tag", value_name = "TAG", value_delimiter = ',', value_parser = parse_tag)]
    pub tags: Vec<String>,
}

impl AddArgs {
    /// The options win over what the title says. `None` if there is no title.
    pub fn read(
        &self,
        title: &str,
        default_project: Option<String>,
        now: NaiveDateTime,
    ) -> Option<NewTask> {
        let mut quick = if self.raw {
            Quick {
                title: title.to_owned(),
                ..Quick::default()
            }
        } else {
            quick::parse(title, now)
        };
        if self.project.is_some() || self.no_project {
            quick.project_choice = Some(self.project.clone());
        }
        quick.priority = self.priority.or(quick.priority);
        quick.due = self.due.or(quick.due);
        quick.time = self.time.or(quick.time);
        quick.repeat = self.repeat.or(quick.repeat);
        if quick.time.is_some() || quick.repeat.is_some() {
            quick.due.get_or_insert(now.date());
        }
        self.tags.iter().for_each(|tag| quick.tags.insert(tag));
        quick.into_task(default_project)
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
            due_by: None,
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
const EDITABLE: [&str; 12] = [
    "title",
    "project",
    "no_project",
    "priority",
    "due",
    "no_due",
    "time",
    "no_time",
    "repeat",
    "no_repeat",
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

    /// New due date: YYYY-MM-DD, 15/1, today, tomorrow, fri, viernes, +3d, +2w
    #[arg(short, long, value_name = "DATE", value_parser = parse_due)]
    pub due: Option<NaiveDate>,

    /// Remove the due date
    #[arg(long, conflicts_with = "due")]
    pub no_due: bool,

    /// New time of the day, such as 16:00
    #[arg(long, value_name = "TIME")]
    pub time: Option<Time>,

    /// Remove the time
    #[arg(long, conflicts_with = "time")]
    pub no_time: bool,

    /// Come back after completing it: 1d, 2w, 1m, 1y or weekdays
    #[arg(long, value_name = "PERIOD")]
    pub repeat: Option<Repeat>,

    /// Stop repeating
    #[arg(long, conflicts_with = "repeat")]
    pub no_repeat: bool,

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
