//! State of the full-screen view and what each key does to it.

use std::mem;

use anyhow::{Result, anyhow};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::widgets::TableState;

use super::input::Input;
use super::line;
use crate::repo;
use crate::store::Store;
use crate::task::{Filter, Task};

const PAGE: usize = 10;

pub struct App {
    store: Store,
    pub filter: Filter,
    pub tasks: Vec<Task>,
    /// Which row is selected, and how far the list has scrolled.
    pub table: TableState,
    pub mode: Mode,
    pub notice: Option<Notice>,
    should_quit: bool,
}

/// What the keys are for at the moment.
#[derive(Debug, Default)]
pub enum Mode {
    #[default]
    Browse,
    Search(Input),
    Add(Input),
    Edit(i64, Input),
    ConfirmDelete(i64),
}

/// The outcome of the last key, shown until the next one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    Info(String),
    Error(String),
}

impl App {
    pub fn new(store: Store, filter: Filter) -> Result<Self> {
        let mut app = Self {
            store,
            filter,
            tasks: Vec::new(),
            table: TableState::new(),
            mode: Mode::Browse,
            notice: None,
            should_quit: false,
        };
        app.reload(None)?;
        Ok(app)
    }

    pub fn should_quit(&self) -> bool {
        self.should_quit
    }

    pub fn selected(&self) -> Option<&Task> {
        self.tasks.get(self.table.selected()?)
    }

    /// Picks up changes made by other processes.
    pub fn refresh(&mut self) {
        let selected = self.selected().map(|task| task.id);
        if let Err(err) = self.reload(selected) {
            self.fail(&err);
        }
    }

    pub fn on_key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.should_quit = true;
            return;
        }
        self.notice = None;
        // Each handler puts its mode back if it has to continue.
        let result = match mem::take(&mut self.mode) {
            Mode::Browse => self.on_browse_key(key),
            Mode::Search(input) => self.on_search_key(input, key),
            Mode::Add(input) => self.on_add_key(input, key),
            Mode::Edit(id, input) => self.on_edit_key(id, input, key),
            Mode::ConfirmDelete(id) => self.on_confirm_key(id, key),
        };
        if let Err(err) = result {
            self.fail(&err);
        }
    }

    fn on_browse_key(&mut self, key: KeyEvent) -> Result<()> {
        let current = self.table.selected().unwrap_or(0);
        match key.code {
            KeyCode::Char('q') => self.should_quit = true,
            KeyCode::Down | KeyCode::Char('j') => self.select(current + 1),
            KeyCode::Up | KeyCode::Char('k') => self.select(current.saturating_sub(1)),
            KeyCode::PageDown => self.select(current + PAGE),
            KeyCode::PageUp => self.select(current.saturating_sub(PAGE)),
            KeyCode::Home | KeyCode::Char('g') => self.select(0),
            KeyCode::End | KeyCode::Char('G') => self.select(usize::MAX),
            KeyCode::Char(' ') | KeyCode::Enter => return self.toggle(),
            KeyCode::Tab => return self.next_status(),
            KeyCode::Char('/') => self.mode = Mode::Search(Input::new(self.filter.text.clone())),
            KeyCode::Esc => return self.search(String::new()),
            KeyCode::Char('a') => self.mode = Mode::Add(Input::default()),
            KeyCode::Char('e') => {
                if let Some(task) = self.selected() {
                    self.mode = Mode::Edit(task.id, Input::new(line::format(task)));
                }
            }
            KeyCode::Char('d') | KeyCode::Delete => {
                if let Some(task) = self.selected() {
                    self.mode = Mode::ConfirmDelete(task.id);
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// The list follows the text while it is being typed.
    fn on_search_key(&mut self, mut input: Input, key: KeyEvent) -> Result<()> {
        match key.code {
            KeyCode::Enter => Ok(()),
            KeyCode::Esc => self.search(String::new()),
            _ => {
                input.on_key(key);
                let text = input.text().to_owned();
                self.mode = Mode::Search(input);
                self.search(text)
            }
        }
    }

    fn on_add_key(&mut self, mut input: Input, key: KeyEvent) -> Result<()> {
        match key.code {
            KeyCode::Esc => {}
            KeyCode::Enter if input.text().trim().is_empty() => {}
            KeyCode::Enter => match line::parse(input.text()) {
                Ok(args) => {
                    let project = self.filter.project.clone();
                    let new = args.into_task(project.or_else(repo::current_project));
                    let task = self.store.add(&new)?;
                    self.reload(Some(task.id))?;
                    self.inform("Added", &task);
                }
                Err(message) => {
                    self.mode = Mode::Add(input);
                    return Err(anyhow!(message));
                }
            },
            _ => {
                input.on_key(key);
                self.mode = Mode::Add(input);
            }
        }
        Ok(())
    }

    fn on_edit_key(&mut self, id: i64, mut input: Input, key: KeyEvent) -> Result<()> {
        match key.code {
            KeyCode::Esc => {}
            KeyCode::Enter => match line::parse(input.text()) {
                Ok(args) => {
                    // The line had every field, so what is missing was removed on purpose.
                    let new = args.into_task(None);
                    let task = self.store.update(&Task {
                        title: new.title,
                        project: new.project,
                        priority: new.priority,
                        due: new.due,
                        tags: new.tags,
                        ..self.store.get(id)?
                    })?;
                    self.reload(Some(id))?;
                    self.inform("Updated", &task);
                }
                Err(message) => {
                    self.mode = Mode::Edit(id, input);
                    return Err(anyhow!(message));
                }
            },
            _ => {
                input.on_key(key);
                self.mode = Mode::Edit(id, input);
            }
        }
        Ok(())
    }

    /// Anything other than an explicit yes cancels.
    fn on_confirm_key(&mut self, id: i64, key: KeyEvent) -> Result<()> {
        if key.code == KeyCode::Char('y') {
            let deleted = self.store.remove(&[id])?;
            self.reload(None)?;
            self.inform("Deleted", &deleted[0]);
        }
        Ok(())
    }

    fn toggle(&mut self) -> Result<()> {
        let Some(task) = self.selected() else {
            return Ok(());
        };
        let (id, was_done) = (task.id, task.is_done());
        let (action, changed) = if was_done {
            ("Reopened", self.store.reopen(&[id])?)
        } else {
            ("Completed", self.store.complete(&[id])?)
        };
        // The task moves or leaves the list; the cursor stays, ready for the next one.
        self.reload(None)?;
        self.inform(action, &changed[0]);
        Ok(())
    }

    /// Pending, all, done.
    fn next_status(&mut self) -> Result<()> {
        self.filter.done = match self.filter.done {
            Some(false) => None,
            None => Some(true),
            Some(true) => Some(false),
        };
        self.reload(self.selected().map(|task| task.id))
    }

    fn search(&mut self, text: String) -> Result<()> {
        self.filter.text = text;
        self.reload(self.selected().map(|task| task.id))
    }

    /// Reads the list again and selects a task by id, or keeps the same row.
    fn reload(&mut self, select: Option<i64>) -> Result<()> {
        self.tasks = self.store.list(&self.filter)?;
        let row = select.and_then(|id| self.tasks.iter().position(|task| task.id == id));
        self.select(row.or(self.table.selected()).unwrap_or(0));
        Ok(())
    }

    fn select(&mut self, row: usize) {
        let last = self.tasks.len().checked_sub(1);
        self.table.select(last.map(|last| row.min(last)));
    }

    fn inform(&mut self, action: &str, task: &Task) {
        let text = format!("{action} #{} {}", task.id, task.title);
        self.notice = Some(Notice::Info(text));
    }

    fn fail(&mut self, err: &anyhow::Error) {
        self.notice = Some(Notice::Error(format!("{err:#}")));
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::task::{NewTask, Priority};

    /// Pending tasks "One" to "Three", in that order.
    pub fn app() -> App {
        let store = Store::in_memory();
        for title in ["One", "Two", "Three"] {
            let task = NewTask {
                title: title.into(),
                project: Some("api".into()),
                priority: Priority::Medium,
                due: None,
                tags: Default::default(),
            };
            store.add(&task).unwrap();
        }
        let filter = Filter {
            done: Some(false),
            ..Filter::default()
        };
        App::new(store, filter).unwrap()
    }

    /// Types a text; `\n` is Enter and `\x1b` is Escape.
    pub fn press(app: &mut App, keys: &str) {
        for key in keys.chars() {
            let code = match key {
                '\n' => KeyCode::Enter,
                '\t' => KeyCode::Tab,
                '\x1b' => KeyCode::Esc,
                other => KeyCode::Char(other),
            };
            app.on_key(code.into());
        }
    }

    fn titles(app: &App) -> Vec<&str> {
        app.tasks.iter().map(|task| task.title.as_str()).collect()
    }

    fn selected(app: &App) -> &str {
        &app.selected().unwrap().title
    }

    #[test]
    fn the_cursor_stays_inside_the_list() {
        let mut app = app();
        press(&mut app, "k");
        assert_eq!(selected(&app), "One");
        press(&mut app, "jjjjj");
        assert_eq!(selected(&app), "Three");
        press(&mut app, "g");
        assert_eq!(selected(&app), "One");
        press(&mut app, "G");
        assert_eq!(selected(&app), "Three");
    }

    #[test]
    fn completing_moves_on_to_the_next_task() {
        let mut app = app();
        press(&mut app, "j ");
        assert_eq!(titles(&app), ["One", "Three"]);
        assert_eq!(selected(&app), "Three");

        // Tab goes through all and done, where it can be reopened.
        press(&mut app, "\t");
        assert_eq!(titles(&app), ["One", "Three", "Two"]);
        press(&mut app, "\t");
        assert_eq!(titles(&app), ["Two"]);
        press(&mut app, " \t");
        assert_eq!(titles(&app), ["One", "Two", "Three"]);
    }

    #[test]
    fn completing_the_last_tasks_leaves_an_empty_list_that_still_works() {
        let mut app = app();
        press(&mut app, "    jked");
        assert!(app.tasks.is_empty() && app.selected().is_none());
        assert!(matches!(app.mode, Mode::Browse));
        press(&mut app, "aNew\n");
        assert_eq!(selected(&app), "New");
    }

    #[test]
    fn the_list_is_filtered_while_typing() {
        let mut app = app();
        press(&mut app, "/t");
        assert_eq!(titles(&app), ["Two", "Three"]);
        press(&mut app, "h\n");
        assert_eq!(titles(&app), ["Three"]);
        press(&mut app, "\x1b");
        assert_eq!(titles(&app).len(), 3);
        assert_eq!(selected(&app), "Three");
    }

    #[test]
    fn adding_uses_the_syntax_of_the_command_line() {
        let mut app = app();
        app.filter.project = Some("api".into());
        press(&mut app, "aFix #12 -P high -t bug\n");
        let task = app.selected().unwrap();
        assert_eq!(task.title, "Fix #12");
        assert_eq!(task.priority, Priority::High);
        assert_eq!(task.tags.to_string(), "#bug");
        assert_eq!(task.project.as_deref(), Some("api"));
    }

    #[test]
    fn a_mistake_can_be_corrected_without_typing_it_all_again() {
        let mut app = app();
        press(&mut app, "aNew -d somedax\n");
        assert!(matches!(app.notice, Some(Notice::Error(_))));
        let Mode::Add(input) = &app.mode else {
            panic!("the input was lost");
        };
        assert_eq!(input.text(), "New -d somedax");
        assert_eq!(app.tasks.len(), 3);
    }

    #[test]
    fn editing_replaces_every_field() {
        let mut app = app();
        press(&mut app, "e");
        app.on_key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
        press(&mut app, "Renamed\n");
        let task = app.selected().unwrap();
        assert_eq!((task.id, task.title.as_str()), (1, "Renamed"));
        assert_eq!(task.project, None);
    }

    #[test]
    fn deleting_needs_confirmation() {
        let mut app = app();
        press(&mut app, "dn");
        assert_eq!(app.tasks.len(), 3);
        press(&mut app, "dy");
        assert_eq!(titles(&app), ["Two", "Three"]);
    }

    #[test]
    fn a_task_deleted_elsewhere_is_an_error_not_a_crash() {
        let mut app = app();
        app.store.remove(&[1]).unwrap();
        press(&mut app, " ");
        assert!(matches!(app.notice, Some(Notice::Error(_))));
        app.refresh();
        assert_eq!(titles(&app), ["Two", "Three"]);
    }
}
