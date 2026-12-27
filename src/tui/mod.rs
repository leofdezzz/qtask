//! The full-screen views: `qtask ui`, only with the tasks, and `qtask panel`.
//!
//! Each part keeps its state and reacts to keys without touching the real terminal, which is why
//! they can be tested without one.

mod input;
mod monitor;
pub mod panel;
mod tasks;
mod widgets;

use std::io::{self, IsTerminal};
use std::time::Duration;

use anyhow::{Result, ensure};
use chrono::Local;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyModifiers};
use ratatui::text::{Line, Span};
use ratatui::{DefaultTerminal, Frame};

use crate::lang::Lang;
use crate::store::Store;
use crate::task::Filter;
use tasks::TaskList;

/// How often to look for changes made from other terminals or from the web page.
const REFRESH: Duration = Duration::from_millis(500);

pub fn run(store: Store, filter: Filter, lang: Lang) -> Result<()> {
    let now = Local::now().naive_local();
    let mut tasks = TaskList::new(store, filter, lang, now)?;
    let mut is_helping = false;
    in_terminal("ui", |terminal| {
        loop {
            let now = Local::now().naive_local();
            tasks.refresh(now);
            terminal.draw(|frame| {
                tasks.draw_screen(frame, now);
                if is_helping {
                    draw_keys(frame, &tasks::keys(lang), lang);
                }
            })?;
            if let Some(key) = next_key(REFRESH)? {
                if is_ctrl_c(key) || (key.code == KeyCode::Char('q') && !tasks.is_typing()) {
                    return Ok(());
                }
                if is_helping {
                    is_helping = false;
                } else if key.code == KeyCode::Char('?') && !tasks.is_typing() {
                    is_helping = true;
                } else {
                    tasks.on_key(key, now);
                }
            }
        }
    })
}

/// Restores the terminal at the end, whatever happens inside.
fn in_terminal(name: &str, run: impl FnOnce(&mut DefaultTerminal) -> Result<()>) -> Result<()> {
    ensure!(
        io::stdin().is_terminal() && io::stdout().is_terminal(),
        "`qtask {name}` needs an interactive terminal"
    );
    let mut terminal = ratatui::try_init()?;
    let result = run(&mut terminal);
    ratatui::try_restore()?;
    result
}

fn draw_keys(frame: &mut Frame, keys: &[(&str, &str)], lang: Lang) {
    let inner = widgets::popup(
        frame,
        lang.pick("Keys", "Teclas"),
        60,
        keys.len() as u16 + 2,
    );
    let rows = keys.iter().map(|(key, action)| {
        Line::from(vec![
            Span::styled(format!("{key:<11}"), widgets::BOLD),
            Span::raw(*action),
        ])
    });
    widgets::lines(frame, inner, rows.collect());
}

fn next_key(wait: Duration) -> Result<Option<KeyEvent>> {
    if event::poll(wait)?
        && let Event::Key(key) = event::read()?
        && !key.is_release()
    {
        return Ok(Some(key));
    }
    Ok(None)
}

fn is_ctrl_c(key: KeyEvent) -> bool {
    key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c')
}
