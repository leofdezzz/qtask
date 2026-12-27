//! Runs each command: turns arguments into store calls and prints the result.

use std::io::Write;
use std::path::PathBuf;

use anyhow::{Context, Result, ensure};
use chrono::Local;
use clap::CommandFactory;
use clap_complete::Shell;

use crate::cli::{Cli, Command, EditArgs, FilterArgs, SearchArgs, StatusFilter};
use crate::render::{self, Output};
use crate::repo;
use crate::store::Store;
use crate::task::{Filter, Task};
use crate::tui;

pub fn run(cli: Cli, out: &mut impl Write) -> Result<()> {
    let command = cli.command.unwrap_or(Command::List(FilterArgs::default()));
    if matches!(command, Command::Ui(_) | Command::Completions { .. }) {
        ensure!(!cli.json, "--json does not work with this command");
    }
    // Handled first because it must not create the database.
    if let Command::Completions { shell } = command {
        return print_completions(shell, out);
    }

    let path = cli.db.map_or_else(default_db_path, Ok)?;
    let mut store = Store::open(&path)?;

    let output = match command {
        Command::Add(args) => {
            let task = args.into_task(repo::current_project());
            Output::Changed("Added", vec![store.add(&task)?])
        }
        Command::List(args) => Output::Tasks(store.list(&args.into_filter(StatusFilter::Pending))?),
        Command::Search(SearchArgs { words, filter }) => Output::Tasks(store.list(&Filter {
            text: words.join(" "),
            ..filter.into_filter(StatusFilter::All)
        })?),
        Command::Done(args) => Output::Changed("Completed", store.complete(&args.ids)?),
        Command::Reopen(args) => Output::Changed("Reopened", store.reopen(&args.ids)?),
        Command::Edit(args) => Output::Changed("Updated", vec![edit(&store, args)?]),
        Command::Rm(args) => Output::Changed("Deleted", store.remove(&args.ids)?),
        Command::Projects => Output::Projects(store.projects()?),
        Command::Ui(args) => return tui::run(store, args.into_filter(StatusFilter::Pending)),
        Command::Completions { .. } => unreachable!("handled above"),
    };

    if cli.json {
        render::json(out, &output)
    } else {
        Ok(render::text(out, &output, Local::now().date_naive())?)
    }
}

fn default_db_path() -> Result<PathBuf> {
    let data = dirs::data_dir().context("no user data folder found; use --db or QTASK_DB")?;
    Ok(data.join("qtask").join("qtask.db"))
}

fn print_completions(shell: Shell, out: &mut impl Write) -> Result<()> {
    // `generate` panics if it cannot write, so it gets a buffer.
    let mut script = Vec::new();
    clap_complete::generate(shell, &mut Cli::command(), "qtask", &mut script);
    Ok(out.write_all(&script)?)
}

fn edit(store: &Store, args: EditArgs) -> Result<Task> {
    let current = store.get(args.id)?;
    let mut tags = current.tags.clone();
    args.tags.iter().for_each(|tag| tags.insert(tag));
    args.untag.iter().for_each(|tag| tags.remove(tag));

    store.update(&Task {
        title: args.title.unwrap_or(current.title),
        project: args
            .project
            .or(current.project)
            .filter(|_| !args.no_project),
        priority: args.priority.unwrap_or(current.priority),
        due: args.due.or(current.due).filter(|_| !args.no_due),
        tags,
        ..current
    })
}
