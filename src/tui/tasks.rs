//! The list of tasks and everything that can be done to it from the keyboard.

use std::mem;

use anyhow::Result;
use chrono::NaiveDateTime;
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Padding, Paragraph};
use unicode_width::UnicodeWidthStr;

use super::input::Input;
use super::widgets::{ACCENT, BOLD, DIM, WARNING, lines, shorten};
use crate::agenda::{self, Group};
use crate::lang::Lang;
use crate::quick::{self, Quick};
use crate::store::{Action, Store};
use crate::task::{Filter, Priority, Task};
use crate::text::fold;
use crate::{repo, style};

const PAGE: usize = 10;

pub struct TaskList {
    store: Store,
    lang: Lang,
    filter: Filter,
    rows: Vec<(Group, Task)>,
    selected: usize,
    mode: Mode,
    notice: Option<Notice>,
    /// Names to complete while typing.
    projects: Vec<String>,
    tags: Vec<String>,
    /// To know when to read the tasks again.
    version: i64,
    now: NaiveDateTime,
}

/// What the keys are for at the moment.
#[derive(Debug, Default)]
enum Mode {
    #[default]
    Browse,
    Search(Input),
    Add(Input),
    Edit(i64, Input),
}

/// The outcome of the last key, shown until the next one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    Info(String),
    Error(String),
}

impl TaskList {
    pub fn new(store: Store, filter: Filter, lang: Lang, now: NaiveDateTime) -> Result<Self> {
        let mut list = Self {
            store,
            lang,
            filter,
            rows: Vec::new(),
            selected: 0,
            mode: Mode::Browse,
            notice: None,
            projects: Vec::new(),
            tags: Vec::new(),
            version: 0,
            now,
        };
        list.reload(None)?;
        Ok(list)
    }

    pub fn is_typing(&self) -> bool {
        !matches!(self.mode, Mode::Browse)
    }

    pub fn selected(&self) -> Option<&Task> {
        self.rows.get(self.selected).map(|(_, task)| task)
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn notice(&self) -> Option<&Notice> {
        self.notice.as_ref()
    }

    /// Picks up changes made by others, and the change of day.
    pub fn refresh(&mut self, now: NaiveDateTime) {
        let is_new_day = self.now.date() != now.date();
        self.now = now;
        let result = self.store.version().and_then(|version| {
            if version != self.version || is_new_day {
                self.reload(self.selected().map(|task| task.id))?;
            }
            Ok(())
        });
        if let Err(err) = result {
            self.fail(&err);
        }
    }

    pub fn on_key(&mut self, key: KeyEvent, now: NaiveDateTime) {
        self.now = now;
        self.notice = None;
        // The keys that keep the mode put it back.
        let result = match mem::take(&mut self.mode) {
            Mode::Browse => self.on_browse_key(key),
            Mode::Search(input) => self.on_search_key(input, key),
            Mode::Add(input) => self.on_line_key(None, input, key),
            Mode::Edit(id, input) => self.on_line_key(Some(id), input, key),
        };
        if let Err(err) = result {
            self.fail(&err);
        }
    }

    fn on_browse_key(&mut self, key: KeyEvent) -> Result<()> {
        let today = self.now.date();
        match key.code {
            KeyCode::Char('z') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                return self.undo();
            }
            _ if key.modifiers.contains(KeyModifiers::CONTROL) => {}
            KeyCode::Down | KeyCode::Char('j') => self.select(self.selected + 1),
            KeyCode::Up | KeyCode::Char('k') => self.select(self.selected.saturating_sub(1)),
            KeyCode::PageDown => self.select(self.selected + PAGE),
            KeyCode::PageUp => self.select(self.selected.saturating_sub(PAGE)),
            KeyCode::Home | KeyCode::Char('g') => self.select(0),
            KeyCode::End | KeyCode::Char('G') => self.select(usize::MAX),
            KeyCode::Char(' ') | KeyCode::Enter => return self.toggle(),
            KeyCode::Tab => return self.next_status(),
            KeyCode::Char('p') => return self.next_project(),
            KeyCode::Char('/') => self.mode = Mode::Search(Input::new(self.filter.text.clone())),
            KeyCode::Esc => {
                self.filter.project = None;
                return self.search(String::new());
            }
            KeyCode::Char('a') => self.mode = Mode::Add(Input::default()),
            KeyCode::Char('e') => {
                if let Some(task) = self.selected() {
                    self.mode = Mode::Edit(task.id, Input::new(quick::format(task)));
                }
            }
            KeyCode::Char('d') | KeyCode::Delete => return self.delete(),
            KeyCode::Char('u') => return self.undo(),
            KeyCode::Char('t') => return self.change(|task| task.due = Some(today)),
            KeyCode::Char('>') => return self.postpone(1),
            KeyCode::Char('<') => return self.postpone(-1),
            KeyCode::Char('w') => return self.postpone(7),
            KeyCode::Char('0') => return self.change(|task| task.due = None),
            KeyCode::Char('+') => {
                return self.change(|task| {
                    task.priority = match task.priority {
                        Priority::Low => Priority::Medium,
                        _ => Priority::High,
                    }
                });
            }
            KeyCode::Char('-') => {
                return self.change(|task| {
                    task.priority = match task.priority {
                        Priority::High => Priority::Medium,
                        _ => Priority::Low,
                    }
                });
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

    /// Adds a task, or edits the one of the id.
    fn on_line_key(&mut self, id: Option<i64>, mut input: Input, key: KeyEvent) -> Result<()> {
        let is_empty = input.text().trim().is_empty();
        match key.code {
            KeyCode::Esc => return Ok(()),
            KeyCode::Enter if is_empty => return Ok(()),
            KeyCode::Enter => {
                let quick = quick::parse(input.text(), self.now);
                // An edited line had every field, so what is missing was removed on purpose.
                let project = id.is_none().then(|| self.default_project()).flatten();
                if let Some(new) = quick.into_task(project) {
                    let (action, task) = match id {
                        None => (Action::Added, self.store.add(&[new])?.remove(0)),
                        Some(id) => {
                            let task = self.store.get(id)?.with(new);
                            (Action::Updated, self.store.update(&task)?)
                        }
                    };
                    self.reload(Some(task.id))?;
                    self.inform(action, &task);
                    return Ok(());
                }
                let error = self.lang.pick("It needs a title", "Le falta el título");
                self.notice = Some(Notice::Error(error.to_owned()));
            }
            KeyCode::Tab => {
                if let Some(rest) = self.completion(&input) {
                    input.insert(&format!("{rest} "));
                }
            }
            _ => input.on_key(key),
        }
        self.mode = match id {
            None => Mode::Add(input),
            Some(id) => Mode::Edit(id, input),
        };
        Ok(())
    }

    /// The project on screen, or else the one of the current folder.
    fn default_project(&self) -> Option<String> {
        self.filter.project.clone().or_else(repo::current_project)
    }

    /// The rest of the `@project` or `#tag` being typed.
    fn completion(&self, input: &Input) -> Option<String> {
        let word = input.word();
        let (names, start) = if let Some(start) = word.strip_prefix('@') {
            (&self.projects, start)
        } else {
            (&self.tags, word.strip_prefix('#')?)
        };
        if start.is_empty() {
            return None;
        }
        let name = names.iter().find(|name| {
            // One that has to be quoted cannot be completed halfway.
            !name.contains(' ')
                && name.is_char_boundary(start.len())
                && name.len() > start.len()
                && fold(&name[..start.len()]) == fold(start)
        })?;
        Some(name[start.len()..].to_owned())
    }

    fn toggle(&mut self) -> Result<()> {
        let Some(task) = self.selected() else {
            return Ok(());
        };
        let (id, was_done) = (task.id, task.is_done());
        let (action, mut changed) = if was_done {
            (Action::Reopened, self.store.reopen(&[id])?)
        } else {
            (Action::Completed, self.store.complete(&[id])?.tasks)
        };
        // The task moves or leaves the list; the cursor stays, ready for the next one.
        self.reload(None)?;
        self.inform(action, &changed.remove(0));
        Ok(())
    }

    fn delete(&mut self) -> Result<()> {
        if let Some(id) = self.selected().map(|task| task.id) {
            let deleted = self.store.remove(&[id])?;
            self.reload(None)?;
            self.inform(Action::Deleted, &deleted[0]);
        }
        Ok(())
    }

    fn undo(&mut self) -> Result<()> {
        let undone = self.store.undo()?;
        let Some(undone) = undone else {
            let text = self
                .lang
                .pick("Nothing to undo", "No hay nada que deshacer");
            self.notice = Some(Notice::Info(text.to_owned()));
            return Ok(());
        };
        let title = undone.tasks.first().map_or("", |task| &task.title);
        let text = format!("{} {title}", self.lang.pick("Undone:", "Deshecho:"));
        self.reload(undone.tasks.first().map(|task| task.id))?;
        self.notice = Some(Notice::Info(text));
        Ok(())
    }

    fn change(&mut self, change: impl FnOnce(&mut Task)) -> Result<()> {
        if let Some(mut task) = self.selected().cloned() {
            change(&mut task);
            let task = self.store.update(&task)?;
            self.reload(Some(task.id))?;
            self.inform(Action::Updated, &task);
        }
        Ok(())
    }

    /// Moves the date some days, counting from today if it is late or has none.
    fn postpone(&mut self, days: i64) -> Result<()> {
        let today = self.now.date();
        self.change(|task| {
            let from = match task.due {
                Some(due) if due > today || days < 0 => due,
                _ => today,
            };
            task.due = from.checked_add_signed(chrono::TimeDelta::days(days));
        })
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

    /// Each project in turn, and then all of them again.
    fn next_project(&mut self) -> Result<()> {
        let current = self.filter.project.as_deref().map(fold);
        let index = current.and_then(|current| {
            let mut names = self.projects.iter();
            names.position(|name| fold(name) == current)
        });
        self.filter.project = match (index, &self.filter.project) {
            (Some(index), _) => self.projects.get(index + 1).cloned(),
            (None, None) => self.projects.first().cloned(),
            (None, Some(_)) => None,
        };
        self.reload(self.selected().map(|task| task.id))
    }

    fn search(&mut self, text: String) -> Result<()> {
        self.filter.text = text;
        self.reload(self.selected().map(|task| task.id))
    }

    /// Reads the list again and selects a task by id, or keeps the same row.
    fn reload(&mut self, select: Option<i64>) -> Result<()> {
        self.version = self.store.version()?;
        self.rows = agenda::sort(self.store.list(&self.filter)?, self.now.date());
        let projects = self.store.projects()?;
        self.projects = projects
            .into_iter()
            .filter_map(|project| project.name)
            .collect();
        self.tags = self.store.tags()?;
        let row = select.and_then(|id| self.rows.iter().position(|(_, task)| task.id == id));
        self.select(row.unwrap_or(self.selected));
        Ok(())
    }

    fn select(&mut self, row: usize) {
        self.selected = row.min(self.rows.len().saturating_sub(1));
    }

    fn inform(&mut self, action: Action, task: &Task) {
        let action = match action {
            Action::Added => self.lang.pick("Added:", "Añadida:"),
            Action::Completed => self.lang.pick("Done:", "Hecha:"),
            Action::Reopened => self.lang.pick("Pending again:", "Pendiente de nuevo:"),
            Action::Updated => self.lang.pick("Changed:", "Cambiada:"),
            Action::Deleted => self.lang.pick("Deleted:", "Borrada:"),
        };
        let undo = self.lang.pick("u to undo", "u para deshacer");
        self.notice = Some(Notice::Info(format!("{action} {}   {undo}", task.title)));
    }

    fn fail(&mut self, err: &anyhow::Error) {
        self.notice = Some(Notice::Error(format!("{err:#}")));
    }

    // Drawing

    /// The whole screen of `qtask ui`.
    pub fn draw_screen(&self, frame: &mut Frame, now: NaiveDateTime) {
        let [header, body, footer] = Layout::vertical([
            Constraint::Length(2),
            Constraint::Fill(1),
            Constraint::Length(1),
        ])
        .areas(frame.area());
        frame.render_widget(self.header(true), header);
        self.draw(frame, body, now);

        let footer_line = match (&self.notice, &self.mode) {
            (Some(Notice::Error(text)), _) => Line::styled(format!(" {text} "), WARNING),
            (Some(Notice::Info(text)), _) => Line::raw(text.as_str()),
            (None, Mode::Browse) => Line::styled(
                self.lang.pick(
                    "a add   space done   e edit   u undo   / search   ? all the keys   q quit",
                    "a añadir  espacio hecha  e editar  u deshacer  / buscar  ? teclas  q salir",
                ),
                DIM,
            ),
            (None, Mode::Search(_)) => Line::styled(
                self.lang.pick(
                    "enter keep the filter   esc remove it",
                    "intro dejar el filtro   esc quitarlo",
                ),
                DIM,
            ),
            (None, _) => Line::styled(
                self.lang
                    .pick("enter save   esc cancel", "intro guardar   esc cancelar"),
                DIM,
            ),
        };
        frame.render_widget(footer_line, footer);
    }

    /// The active filters, so that it is always clear why a task is not in the list.
    pub fn header(&self, with_name: bool) -> Line<'static> {
        let mut spans = Vec::new();
        if with_name {
            spans.push(Span::styled("qtask  ", BOLD));
        }
        for (name, done) in [
            (self.lang.pick("Pending", "Pendientes"), Some(false)),
            (self.lang.pick("All", "Todas"), None),
            (self.lang.pick("Done", "Hechas"), Some(true)),
        ] {
            let is_on = self.filter.done == done;
            if with_name || (is_on && done != Some(false)) {
                let style = if is_on { WARNING } else { DIM };
                spans.push(Span::styled(format!(" {name} "), style));
            }
        }
        if let Some(project) = &self.filter.project {
            spans.push(Span::styled(format!("  @{project}"), style::PROJECT));
        }
        if let Some(priority) = self.filter.priority {
            spans.push(Span::styled(
                format!("  {priority}"),
                style::priority(priority),
            ));
        }
        if !self.filter.tags.is_empty() {
            spans.push(Span::styled(format!("  {}", self.filter.tags), style::TAGS));
        }
        if !self.filter.text.is_empty() {
            spans.push(Span::raw(format!("  /{}", self.filter.text)));
        }
        Line::from(spans)
    }

    /// The list and, while something is being typed, the box for it.
    pub fn draw(&self, frame: &mut Frame, area: Rect, now: NaiveDateTime) {
        let height = if self.is_typing() { 4 } else { 0 };
        let [list, prompt] =
            Layout::vertical([Constraint::Fill(1), Constraint::Max(height)]).areas(area);
        self.draw_list(frame, list, now);
        match &self.mode {
            Mode::Browse => {}
            Mode::Search(input) => {
                let title = self.lang.pick("Search", "Buscar");
                let hint = self.lang.pick(
                    "Words of the title, the project or a #tag",
                    "Palabras del título, del proyecto o una #etiqueta",
                );
                self.draw_input(frame, prompt, title, input, Line::styled(hint, DIM));
            }
            Mode::Add(input) => {
                let title = self.lang.pick("New task", "Nueva tarea");
                let preview = self.preview(input, self.default_project());
                self.draw_input(frame, prompt, title, input, preview);
            }
            Mode::Edit(_, input) => {
                let title = self.lang.pick("Edit", "Editar");
                self.draw_input(frame, prompt, title, input, self.preview(input, None));
            }
        }
    }

    fn draw_list(&self, frame: &mut Frame, area: Rect, now: NaiveDateTime) {
        if self.rows.is_empty() {
            let hint = if self.filter.text.is_empty() {
                self.lang.pick(
                    "Nothing here. Press a to add a task.",
                    "No hay nada. Pulsa a para añadir una tarea.",
                )
            } else {
                self.lang.pick(
                    "No task matches. Press esc to see them all.",
                    "Ninguna coincide. Pulsa esc para verlas todas.",
                )
            };
            frame.render_widget(Span::styled(hint, DIM), area);
            return;
        }

        let today = now.date();
        let when_width = self
            .rows
            .iter()
            .map(|(_, task)| self.lang.when(task, today).width())
            .max()
            .unwrap_or(0);
        let mut all = Vec::new();
        let mut selected_line = 0;
        let mut previous = None;
        for (index, (group, task)) in self.rows.iter().enumerate() {
            if previous != Some(group) {
                if previous.is_some() {
                    all.push(Line::default());
                }
                all.push(Line::styled(group.name(self.lang), BOLD));
                previous = Some(group);
            }
            if index == self.selected {
                selected_line = all.len();
            }
            all.push(self.task_line(*group, task, index == self.selected, when_width, now, area));
        }
        // Scrolls just enough to see the selected one, with the title of its group if it is first.
        let height = usize::from(area.height);
        let first = (selected_line + 1).saturating_sub(height);
        all.drain(..first);
        lines(frame, area, all);
    }

    fn task_line(
        &self,
        group: Group,
        task: &Task,
        is_selected: bool,
        when_width: usize,
        now: NaiveDateTime,
        area: Rect,
    ) -> Line<'static> {
        let width = usize::from(area.width);
        let is_done = task.is_done();
        let when = self.lang.when(task, now.date());
        let has_passed = task.moment().is_some_and(|moment| moment <= now) && !is_done;
        let when_style = match group {
            Group::Late => WARNING,
            _ if has_passed => WARNING,
            Group::Today => BOLD,
            _ => DIM,
        };
        let title_style = match (is_done, is_selected) {
            (true, _) => DIM,
            (false, true) => BOLD,
            (false, false) => Style::new(),
        };
        let mark = match (is_done, task.priority) {
            (true, _) => "✓ ",
            (false, Priority::High) => "! ",
            (false, _) => "  ",
        };

        let mut right = String::new();
        if let Some(repeat) = task.repeat {
            right += &format!("  {}", repeat.describe(self.lang));
        }
        if let Some(project) = &task.project {
            right += &format!("  @{project}");
        }
        // In a narrow window the title matters most.
        let start = 2 + when_width + 2 + 2;
        if width < start + right.width() + 24 {
            right.clear();
        }
        let room = width.saturating_sub(start + right.width());
        let tags = match task.tags.to_string() {
            tags if tags.is_empty() || task.title.width() + 2 + tags.width() > room => {
                String::new()
            }
            tags => format!("  {tags}"),
        };

        let gap = when_width - when.width();
        let left = Line::from(vec![
            Span::styled(
                if is_selected { "› " } else { "  " },
                Style::new().fg(ACCENT).bold(),
            ),
            Span::styled(when, when_style),
            Span::raw(" ".repeat(gap + 2)),
            Span::styled(mark, BOLD),
            Span::styled(
                shorten(&task.title, room - tags.width().min(room)),
                title_style,
            ),
            Span::styled(tags, if is_done { DIM } else { style::TAGS.into() }),
        ]);
        let used = left.width() + right.width();
        let mut line = left;
        line.push_span(" ".repeat(width.saturating_sub(used)));
        line.push_span(Span::styled(
            right,
            if is_done { DIM } else { style::PROJECT.into() },
        ));
        line
    }

    /// How the line will be understood, or an example while it is empty.
    fn preview(&self, input: &Input, default_project: Option<String>) -> Line<'static> {
        if input.text().trim().is_empty() {
            let example = self.lang.pick(
                "Call the bank friday at 16:00 @home #money !",
                "Llamar al banco el viernes a las 16:00 @casa #dinero !",
            );
            return Line::styled(example, DIM);
        }
        let quick = quick::parse(input.text(), self.now);
        let project = quick.project_choice.clone().unwrap_or(default_project);
        describe(&quick, project.as_deref(), self.now, self.lang)
    }

    fn draw_input(&self, frame: &mut Frame, area: Rect, title: &str, input: &Input, below: Line) {
        let block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(ACCENT))
            .title(title)
            .title_style(Style::reset().bold())
            .padding(Padding::horizontal(1));
        let inner = block.inner(area);
        frame.render_widget(Clear, area);
        frame.render_widget(block, area);
        if inner.is_empty() {
            return;
        }
        let [text_area, below_area] =
            Layout::vertical([Constraint::Length(1), Constraint::Length(1)]).areas(inner);

        let (before, after) = input.split();
        let mut text = vec![Span::raw(before)];
        if let Some(rest) = self.completion(input).filter(|_| after.is_empty()) {
            text.push(Span::styled(rest, DIM));
        }
        text.push(Span::raw(after));
        // Scrolls sideways when the text does not fit, to keep the cursor visible.
        let column = input.cursor_column() as u16;
        let scroll = (column + 1).saturating_sub(text_area.width);
        frame.render_widget(
            Paragraph::new(Line::from(text)).scroll((0, scroll)),
            text_area,
        );
        frame.render_widget(below, below_area);
        frame.set_cursor_position(Position::new(text_area.x + column - scroll, text_area.y));
    }
}

/// What each key does, for the help.
pub fn keys(lang: Lang) -> [(&'static str, &'static str); 12] {
    lang.pick(
        [
            ("a", "add a task, as you would say it"),
            ("space", "done, or pending again"),
            ("e", "edit"),
            ("d", "delete"),
            ("u", "undo the last change, whatever it was"),
            ("t  >  <", "for today, a day later, a day earlier"),
            ("w  0", "a week later, no date"),
            ("+  -", "more or less urgent"),
            ("/  p", "search, only one project"),
            ("tab", "pending, all or done"),
            ("esc", "remove the filters"),
            ("j k ↑ ↓", "move"),
        ],
        [
            ("a", "añadir una tarea, como la dirías"),
            ("espacio", "hecha, o pendiente otra vez"),
            ("e", "editar"),
            ("d", "borrar"),
            ("u", "deshacer el último cambio, sea cual sea"),
            ("t  >  <", "para hoy, un día después, un día antes"),
            ("w  0", "una semana después, sin fecha"),
            ("+  -", "más o menos urgente"),
            ("/  p", "buscar, solo un proyecto"),
            ("tab", "pendientes, todas o hechas"),
            ("esc", "quitar los filtros"),
            ("j k ↑ ↓", "moverse"),
        ],
    )
}

fn describe(quick: &Quick, project: Option<&str>, now: NaiveDateTime, lang: Lang) -> Line<'static> {
    let mut parts = Vec::new();
    if let Some(due) = quick.due {
        let time = quick.time.map_or(String::new(), |time| format!(", {time}"));
        let text = lang.exact_date(due, now.date()) + &time;
        parts.push(Span::styled(text, BOLD));
    }
    if let Some(repeat) = quick.repeat {
        parts.push(Span::raw(repeat.describe(lang)));
    }
    if let Some(project) = project {
        parts.push(Span::styled(format!("@{project}"), style::PROJECT));
    }
    if !quick.tags.is_empty() {
        parts.push(Span::styled(quick.tags.to_string(), style::TAGS));
    }
    match quick.priority {
        Some(Priority::High) => parts.push(Span::styled(lang.pick("urgent", "urgente"), BOLD)),
        Some(Priority::Low) => parts.push(Span::raw(lang.pick("not urgent", "sin prisa"))),
        _ => {}
    }
    let mut line = Line::default();
    for (index, part) in parts.into_iter().enumerate() {
        if index > 0 {
            line.push_span("   ");
        }
        line.push_span(part);
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    /// Sunday 27 December 2026, 14:30.
    fn now() -> NaiveDateTime {
        "2026-12-27T14:30:00".parse().unwrap()
    }

    /// Without a date, in that order.
    fn list(titles: &[&str]) -> TaskList {
        let mut store = Store::in_memory();
        let tasks: Vec<_> = titles
            .iter()
            .map(|line| {
                quick::parse(line, now())
                    .into_task(Some("api".into()))
                    .unwrap()
            })
            .collect();
        store.add(&tasks).unwrap();
        let filter = Filter {
            done: Some(false),
            ..Filter::default()
        };
        TaskList::new(store, filter, Lang::En, now()).unwrap()
    }

    /// Types a text; `\n` is Enter and `\x1b` is Escape.
    fn press(list: &mut TaskList, keys: &str) {
        for key in keys.chars() {
            let code = match key {
                '\n' => KeyCode::Enter,
                '\t' => KeyCode::Tab,
                '\x1b' => KeyCode::Esc,
                other => KeyCode::Char(other),
            };
            list.on_key(code.into(), now());
        }
    }

    fn titles(list: &TaskList) -> Vec<&str> {
        list.rows
            .iter()
            .map(|(_, task)| task.title.as_str())
            .collect()
    }

    fn selected(list: &TaskList) -> &str {
        &list.selected().unwrap().title
    }

    fn due(list: &TaskList) -> String {
        list.selected()
            .unwrap()
            .due
            .map_or("-".into(), |due| due.to_string())
    }

    fn screen(list: &TaskList, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| list.draw_screen(frame, now()))
            .unwrap();
        terminal.backend().to_string()
    }

    #[test]
    fn the_cursor_stays_inside_the_list() {
        let mut list = list(&["One", "Two", "Three"]);
        press(&mut list, "k");
        assert_eq!(selected(&list), "One");
        press(&mut list, "jjjjj");
        assert_eq!(selected(&list), "Three");
        press(&mut list, "g");
        assert_eq!(selected(&list), "One");
        press(&mut list, "G");
        assert_eq!(selected(&list), "Three");
    }

    #[test]
    fn completing_moves_on_to_the_next_task() {
        let mut list = list(&["One", "Two", "Three"]);
        press(&mut list, "j ");
        assert_eq!(titles(&list), ["One", "Three"]);
        assert_eq!(selected(&list), "Three");

        // Tab goes through all and done, where it can be reopened.
        press(&mut list, "\t");
        assert_eq!(titles(&list), ["One", "Three", "Two"]);
        press(&mut list, "\t");
        assert_eq!(titles(&list), ["Two"]);
        press(&mut list, " \t");
        assert_eq!(titles(&list), ["One", "Two", "Three"]);
    }

    #[test]
    fn an_empty_list_still_works() {
        let mut list = list(&["One"]);
        press(&mut list, " jkedt>+");
        assert!(list.rows.is_empty() && !list.is_typing());
        press(&mut list, "aNew\n");
        assert_eq!(selected(&list), "New");
    }

    #[test]
    fn the_list_is_filtered_while_typing() {
        let mut list = list(&["One", "Two", "Three"]);
        press(&mut list, "/t");
        assert_eq!(titles(&list), ["Two", "Three"]);
        press(&mut list, "h\n");
        assert_eq!(titles(&list), ["Three"]);
        press(&mut list, "\x1b");
        assert_eq!(titles(&list).len(), 3);
        assert_eq!(selected(&list), "Three");
    }

    #[test]
    fn a_task_is_added_as_it_is_said() {
        let mut list = list(&["One @web #bug"]);
        press(&mut list, "aFix #12 friday at 16:00 ! #bu\t@we\t\n");
        let task = list.selected().unwrap();
        assert_eq!(task.title, "Fix #12");
        assert_eq!(task.priority, Priority::High);
        assert_eq!(task.tags.to_string(), "#bug");
        assert_eq!(task.project.as_deref(), Some("web"));
        assert_eq!(due(&list), "2027-01-01");
    }

    #[test]
    fn typing_shows_how_it_will_be_understood() {
        let mut list = list(&[]);
        press(&mut list, "a");
        assert!(screen(&list, 100, 10).contains("Call the bank friday"));
        press(&mut list, "Rent every month on jan 31 @home");
        let screen = screen(&list, 100, 10);
        assert!(
            screen.contains("Sun 31 Jan 2027   every month   @home"),
            "{screen}"
        );
        press(&mut list, "\x1ba@home\n");
        assert!(matches!(list.notice, Some(Notice::Error(_))));
        assert!(list.is_typing());
    }

    #[test]
    fn editing_replaces_every_field() {
        let mut list = list(&["One friday #bug"]);
        press(&mut list, "e");
        let Mode::Edit(_, input) = &list.mode else {
            panic!("not editing");
        };
        assert_eq!(input.text(), "One @api #bug 2027-01-01");
        let ctrl_u = KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL);
        list.on_key(ctrl_u, now());
        press(&mut list, "Renamed\n");
        let task = list.selected().unwrap();
        assert_eq!((task.id, task.title.as_str()), (1, "Renamed"));
        assert_eq!((&task.project, task.due), (&None, None));
    }

    #[test]
    fn dates_move_with_one_key() {
        let mut list = list(&["Late 2026-12-01"]);
        for (key, expected) in [
            (">", "2026-12-28"),
            (">", "2026-12-29"),
            ("<", "2026-12-28"),
            ("t", "2026-12-27"),
            ("w", "2027-01-03"),
            ("0", "-"),
            (">", "2026-12-28"),
        ] {
            press(&mut list, key);
            assert_eq!(due(&list), expected, "{key}");
        }
        press(&mut list, "uuuuuuu");
        assert_eq!(due(&list), "2026-12-01");
    }

    #[test]
    fn deleting_can_be_undone() {
        let mut list = list(&["One", "Two"]);
        press(&mut list, "d");
        assert_eq!(titles(&list), ["Two"]);
        press(&mut list, "u");
        assert_eq!(titles(&list), ["One", "Two"]);
        assert_eq!(selected(&list), "One");
        press(&mut list, "uu");
        assert_eq!(list.notice, Some(Notice::Info("Nothing to undo".into())));
    }

    #[test]
    fn projects_take_turns() {
        let mut list = list(&["One @web", "Two", "Three"]);
        press(&mut list, "p");
        assert_eq!(titles(&list), ["Two", "Three"]);
        press(&mut list, "p");
        assert_eq!(titles(&list), ["One"]);
        press(&mut list, "p");
        assert_eq!(titles(&list).len(), 3);
    }

    #[test]
    fn a_task_deleted_elsewhere_is_an_error_not_a_crash() {
        let mut list = list(&["One", "Two"]);
        list.store.remove(&[1]).unwrap();
        press(&mut list, " ");
        assert!(matches!(list.notice, Some(Notice::Error(_))));
        list.reload(None).unwrap();
        assert_eq!(titles(&list), ["Two"]);
    }

    #[test]
    fn groups_tasks_by_day() {
        let list = list(&[
            "Renew certificate 2026-12-24 ! #ops",
            "Review PR today at 16:00",
            "Water plants every monday @home",
            "Learn Rust",
        ]);
        let screen = screen(&list, 80, 16);
        for text in [
            "Late",
            "› 24 Dec    ! Renew certificate  #ops",
            "Today",
            "16:00       Review PR",
            "Coming up",
            "tomorrow    Water plants",
            "every week  @home",
            "No date",
        ] {
            assert!(screen.contains(text), "{text:?} is missing:\n{screen}");
        }
    }

    #[test]
    fn the_selected_task_is_always_on_screen() {
        let titles: Vec<_> = (1..50).map(|number| format!("Task {number:02}x")).collect();
        let titles: Vec<_> = titles.iter().map(String::as_str).collect();
        let mut list = list(&titles);
        press(&mut list, "G");
        assert!(
            screen(&list, 60, 12).contains("› "),
            "{}",
            screen(&list, 60, 12)
        );
        press(&mut list, "a");
        assert!(screen(&list, 60, 12).contains("Task 49x"));
    }

    #[test]
    fn fits_in_any_window() {
        for keys in ["", "a", "aText @ap", "e", "/one"] {
            for (width, height) in [(1, 1), (5, 3), (20, 4), (40, 10), (200, 60)] {
                let mut list = list(&["One friday at 9:00 every week #tag", "日本語 ! today"]);
                press(&mut list, keys);
                screen(&list, width, height);
            }
        }
    }
}
