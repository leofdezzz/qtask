//! Runs each command: turns arguments into store calls and prints the result.

use std::io::{self, Write};
use std::path::PathBuf;
use std::time::Duration;
use std::{process, thread};

use anyhow::{Context, Result, ensure};
use chrono::Local;
use clap::CommandFactory;
use clap_complete::Shell;

use crate::cli::{AddArgs, Cli, Command, EditArgs, FilterArgs, SearchArgs, StatusFilter, WebArgs};
use crate::config::{Config, Saved};
use crate::render::{self, Output};
use crate::shared::{Shared, State};
use crate::store::Store;
use crate::task::{Filter, NewTask, Task};
use crate::web::{self, Reach};
use crate::{connect, repo, text, tui};

pub fn run(cli: Cli, out: &mut impl Write) -> Result<()> {
    let command = cli.command.unwrap_or(Command::List(FilterArgs::default()));
    if matches!(
        command,
        Command::Ui(_)
            | Command::Panel
            | Command::Web(_)
            | Command::Connect(_)
            | Command::Completions { .. }
    ) {
        ensure!(!cli.json, "--json does not work with this command");
    }
    // These do not touch the database, so they must not create it.
    match command {
        Command::Completions { shell } => return print_completions(shell, out),
        Command::Connect(args) if args.uninstall => return connect::uninstall(),
        Command::Connect(args) if args.install => return connect::install(args.address),
        Command::Connect(args) => return connect::run(args.address),
        _ => {}
    }

    let path = cli.db.map_or_else(default_db_path, Ok)?;
    let mut store = Store::open(&path)?;
    let today = Local::now().date_naive();

    let output = match command {
        Command::Add(args) => Output::Changed("Added", store.add(&read_tasks(&args)?)?),
        Command::List(args) => Output::Tasks(store.list(&args.into_filter(StatusFilter::Pending))?),
        Command::Today => Output::Tasks(store.list(&Filter {
            due_by: Some(today),
            ..FilterArgs::default().into_filter(StatusFilter::Pending)
        })?),
        Command::Search(SearchArgs { words, filter }) => Output::Tasks(store.list(&Filter {
            text: words.join(" "),
            ..filter.into_filter(StatusFilter::All)
        })?),
        Command::Done(args) => Output::Completed(store.complete(&args.ids)?),
        Command::Reopen(args) => Output::Changed("Reopened", store.reopen(&args.ids)?),
        Command::Edit(args) => Output::Changed("Updated", vec![edit(&mut store, args)?]),
        Command::Rm(args) => Output::Changed("Deleted", store.remove(&args.ids)?),
        Command::Undo => Output::Undone(store.undo()?),
        Command::Projects => Output::Projects(store.projects()?),
        Command::Ui(args) => {
            let filter = args.into_filter(StatusFilter::Pending);
            return tui::run(store, filter, Config::load()?.lang());
        }
        Command::Panel => return tui::panel::run(&path),
        Command::Web(args) => return serve(&args, path),
        Command::Connect(_) | Command::Completions { .. } => unreachable!("handled above"),
    };

    if cli.json {
        render::json(out, &output)
    } else {
        Ok(render::text(out, &output, today)?)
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

/// The task of the arguments, or one for each line of the standard input.
fn read_tasks(args: &AddArgs) -> Result<Vec<NewTask>> {
    let now = Local::now().naive_local();
    let project = repo::current_project();
    if args.title != ["-"] {
        let task = args.read(&args.title.join(" "), project, now);
        return Ok(vec![task.context("the task needs a title")?]);
    }
    let mut tasks = Vec::new();
    for line in io::stdin().lines() {
        if let Some(title) = text::one_line(&line?) {
            tasks.extend(args.read(&title, project.clone(), now));
        }
    }
    ensure!(!tasks.is_empty(), "there are no tasks in the input");
    Ok(tasks)
}

/// The web page on its own, until the program is interrupted.
fn serve(args: &WebArgs, db: PathBuf) -> Result<()> {
    let shared = Shared::new(State::new(Config::load_with_key()?, Saved::load()), db);
    let (reach, host) = if args.lan {
        let ip = web::local_ip().context("this machine is not in a network")?;
        (Reach::Network, ip.to_string())
    } else {
        (Reach::ThisMachine, "127.0.0.1".to_owned())
    };
    let server = web::Server::start(reach, args.port.unwrap_or(0), &shared)?;
    shared.watch()?;
    let address = web::address(&host, server.port(), &shared.lock().config.web.key);
    text::say(&format!("qtask is at {address}"));
    text::say("Press Ctrl+C to stop");
    if !args.no_open && !open(&address) {
        text::say("Open that address in your browser");
    }
    loop {
        shared.tick();
        thread::sleep(Duration::from_millis(500));
    }
}

/// Returns whether there was something to open it with.
fn open(address: &str) -> bool {
    let mut command = if cfg!(target_os = "macos") {
        process::Command::new("open")
    } else if cfg!(windows) {
        process::Command::new("explorer")
    } else {
        process::Command::new("xdg-open")
    };
    let null = process::Stdio::null;
    command.arg(address).stdout(null()).stderr(null());
    command.spawn().is_ok()
}

fn edit(store: &mut Store, args: EditArgs) -> Result<Task> {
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
        time: args.time.or(current.time).filter(|_| !args.no_time),
        repeat: args.repeat.or(current.repeat).filter(|_| !args.no_repeat),
        tags,
        ..current
    })
}
