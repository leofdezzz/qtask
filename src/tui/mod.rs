//! The full-screen view, `qtask ui`.
//!
//! `app` holds the state and reacts to keys, `view` draws it. Neither of them touches
//! the real terminal, which is why they can be tested without one.

mod app;
mod input;
mod line;
mod view;

use std::io::{self, IsTerminal};
use std::time::Duration;

use anyhow::{Result, ensure};
use chrono::Local;
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event};

use crate::store::Store;
use crate::task::Filter;
use app::App;

/// How often to look for changes made from other terminals.
const REFRESH: Duration = Duration::from_secs(2);

pub fn run(store: Store, filter: Filter) -> Result<()> {
    ensure!(
        io::stdin().is_terminal() && io::stdout().is_terminal(),
        "`qtask ui` needs an interactive terminal"
    );
    let mut app = App::new(store, filter)?;
    // This also restores the terminal if the program panics.
    let mut terminal = ratatui::try_init()?;
    let result = event_loop(&mut terminal, &mut app);
    ratatui::try_restore()?;
    result
}

fn event_loop(terminal: &mut DefaultTerminal, app: &mut App) -> Result<()> {
    while !app.should_quit() {
        let today = Local::now().date_naive();
        terminal.draw(|frame| view::draw(frame, app, today))?;

        if !event::poll(REFRESH)? {
            app.refresh();
        } else if let Event::Key(key) = event::read()?
            && key.is_press()
        {
            app.on_key(key);
        }
    }
    Ok(())
}
