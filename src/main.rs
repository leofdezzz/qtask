mod agenda;
mod awake;
mod cli;
mod commands;
mod config;
mod connect;
mod date;
mod focus;
mod lang;
mod notify;
mod quick;
mod render;
mod repeat;
mod repo;
mod shared;
mod store;
mod style;
mod system;
mod tags;
mod task;
mod text;
mod tui;
mod weather;
mod web;

use std::io;
use std::process::ExitCode;

use clap::Parser;

fn main() -> ExitCode {
    let cli = cli::Cli::parse();
    // Drops colors by itself when stdout is not a terminal or NO_COLOR is set.
    let mut out = anstream::stdout().lock();

    match commands::run(cli, &mut out) {
        Ok(()) => ExitCode::SUCCESS,
        // The reader went away, as in `qtask list | head -1`.
        Err(err) if is_broken_pipe(&err) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err:#}");
            ExitCode::FAILURE
        }
    }
}

fn is_broken_pipe(err: &anyhow::Error) -> bool {
    err.downcast_ref::<io::Error>()
        .is_some_and(|err| err.kind() == io::ErrorKind::BrokenPipe)
}
