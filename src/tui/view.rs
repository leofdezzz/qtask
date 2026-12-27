//! Draws the state of the full-screen view.

use chrono::NaiveDate;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Cell, Paragraph, Row, Table};
use unicode_width::UnicodeWidthStr;

use super::app::{App, Mode, Notice};
use super::input::Input;
use crate::render::EMPTY;
use crate::style;
use crate::task::{Filter, Task};

const MAX_PROJECT_WIDTH: usize = 20;
/// The window width from which each column is shown: ID, mark, PRIORITY, DUE, PROJECT, TITLE.
/// In a narrow pane the title matters most.
const SHOWN_FROM: [u16; 6] = [0, 0, 56, 42, 68, 0];
const EXAMPLE: &str = "Fix the login -p api -P high -d fri -t bug";

pub fn draw(frame: &mut Frame, app: &mut App, today: NaiveDate) {
    let [header, list, prompt, footer] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Fill(1),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(frame.area());

    draw_header(frame, &app.filter, app.tasks.len(), header);
    draw_tasks(frame, app, today, list);
    draw_prompt(frame, app, prompt);
    draw_footer(frame, app, footer);
}

/// The active filters, so that it is always clear why a task is not in the list.
fn draw_header(frame: &mut Frame, filter: &Filter, count: usize, area: Rect) {
    let mut spans = vec![Span::styled("qtask", style::BOLD), Span::raw("  ")];
    for (name, done) in [
        ("pending", Some(false)),
        ("all", None),
        ("done", Some(true)),
    ] {
        let style: Style = if filter.done == done {
            Style::new().reversed()
        } else {
            style::DIM.into()
        };
        spans.push(Span::styled(format!(" {name} "), style));
    }
    if let Some(project) = &filter.project {
        spans.push(Span::styled(format!("  {project}"), style::PROJECT));
    }
    if let Some(priority) = filter.priority {
        let style = style::priority(priority);
        spans.push(Span::styled(format!("  {priority}"), style));
    }
    if !filter.tags.is_empty() {
        spans.push(Span::styled(format!("  {}", filter.tags), style::TAGS));
    }
    if !filter.text.is_empty() {
        spans.push(Span::raw(format!("  /{}", filter.text)));
    }

    let noun = if count == 1 { "task" } else { "tasks" };
    spans.push(Span::styled(format!("  {count} {noun}"), style::DIM));
    frame.render_widget(Line::from(spans), area);
}

fn draw_tasks(frame: &mut Frame, app: &mut App, today: NaiveDate, area: Rect) {
    if app.tasks.is_empty() {
        let hint = Span::styled("No tasks here. Press a to add one.", style::DIM);
        frame.render_widget(hint, area);
        return;
    }

    let widest = |width: fn(&Task) -> usize, header: &str| {
        let widths = app.tasks.iter().map(width);
        widths.fold(header.len(), usize::max) as u16
    };
    let id_width = widest(|task| task.id.to_string().len(), "ID");
    let project_width = widest(
        |task| {
            let width = task.project.as_deref().map_or(0, UnicodeWidthStr::width);
            width.min(MAX_PROJECT_WIDTH)
        },
        "PROJECT",
    );
    let widths = [
        Constraint::Length(id_width),
        Constraint::Length(1),
        Constraint::Length(8),
        Constraint::Length(10),
        Constraint::Length(project_width),
        Constraint::Fill(1),
    ];

    let selected = app.table.selected();
    let rows = app.tasks.iter().enumerate().map(|(index, task)| {
        let cells = task_cells(task, today, selected == Some(index));
        Row::new(only_shown(cells, area.width))
    });
    let header = ["ID", "", "PRIORITY", "DUE", "PROJECT", "TITLE"];
    let header = Row::new(only_shown(header, area.width)).style(style::DIM);
    let table = Table::new(rows, only_shown(widths, area.width))
        .header(header)
        .column_spacing(2)
        .row_highlight_style(Style::new().reversed());
    frame.render_stateful_widget(table, area, &mut app.table);
}

fn only_shown<T>(columns: [T; 6], width: u16) -> impl Iterator<Item = T> {
    let columns = columns.into_iter().zip(SHOWN_FROM);
    columns.filter_map(move |(column, from)| (width >= from).then_some(column))
}

fn task_cells(task: &Task, today: NaiveDate, selected: bool) -> [Cell<'_>; 6] {
    // Reversed colors would paint the selected row in patches, so it has none.
    let color = |style: anstyle::Style| match (selected, task.is_done()) {
        (true, _) => Style::new(),
        (false, true) => style::DIM.into(),
        (false, false) => style.into(),
    };
    let due = task.due.map_or(EMPTY.into(), |due| due.to_string());

    let mut title = vec![Span::styled(task.title.as_str(), color(style::PLAIN))];
    if !task.tags.is_empty() {
        let tags = format!("  {}", task.tags);
        title.push(Span::styled(tags, color(style::TAGS)));
    }
    [
        Cell::from(Span::styled(task.id.to_string(), color(style::DIM))),
        Cell::from(Span::styled(
            if task.is_done() { "✓" } else { "" },
            color(style::DIM),
        )),
        Cell::from(Span::styled(
            task.priority.to_string(),
            color(style::priority(task.priority)),
        )),
        Cell::from(Span::styled(due, color(style::due(task, today)))),
        Cell::from(Span::styled(
            task.project.as_deref().unwrap_or(EMPTY),
            color(style::PROJECT),
        )),
        Cell::from(Line::from(title)),
    ]
}

/// The line where things are typed or confirmed.
fn draw_prompt(frame: &mut Frame, app: &App, area: Rect) {
    match &app.mode {
        Mode::Browse => {}
        Mode::Search(input) => draw_input(frame, "/", input, "", area),
        Mode::Add(input) => draw_input(frame, "Add: ", input, EXAMPLE, area),
        Mode::Edit(id, input) => draw_input(frame, &format!("Edit #{id}: "), input, "", area),
        Mode::ConfirmDelete(id) => {
            let task = app.tasks.iter().find(|task| task.id == *id);
            let title = task.map_or("", |task| &task.title);
            let question = format!("Delete #{id} {title}?");
            frame.render_widget(Span::styled(question, style::ERROR), area);
        }
    }
}

fn draw_input(frame: &mut Frame, label: &str, input: &Input, placeholder: &str, area: Rect) {
    let [label_area, text_area] = Layout::horizontal([
        Constraint::Length(label.width() as u16),
        Constraint::Fill(1),
    ])
    .areas(area);
    frame.render_widget(Span::styled(label, style::BOLD), label_area);

    if input.text().is_empty() {
        frame.render_widget(Span::styled(placeholder, style::DIM), text_area);
    }
    // Scrolls sideways when the text does not fit, to keep the cursor visible.
    let column = input.cursor_column() as u16;
    let scroll = (column + 1).saturating_sub(text_area.width);
    if !input.text().is_empty() {
        frame.render_widget(Paragraph::new(input.text()).scroll((0, scroll)), text_area);
    }
    frame.set_cursor_position(Position::new(text_area.x + column - scroll, text_area.y));
}

/// The result of the last key or, if there is none, the keys that can be used.
fn draw_footer(frame: &mut Frame, app: &App, area: Rect) {
    let (text, style) = match (&app.notice, &app.mode) {
        (Some(Notice::Error(text)), _) => (text.as_str(), style::ERROR),
        (Some(Notice::Info(text)), _) => (text.as_str(), style::PLAIN),
        (None, Mode::Browse) => (
            "space done  a add  e edit  d delete  / search  tab status  q quit",
            style::DIM,
        ),
        (None, Mode::Search(_)) => ("enter keep filter  esc clear", style::DIM),
        (None, Mode::Add(_) | Mode::Edit(..)) => ("enter save  esc cancel", style::DIM),
        (None, Mode::ConfirmDelete(_)) => ("y delete  any other key cancels", style::DIM),
    };
    frame.render_widget(Span::styled(text, style), area);
}

#[cfg(test)]
mod tests {
    use super::super::app::tests::{app, press};
    use super::*;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    fn screen(app: &mut App, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        let today = NaiveDate::from_ymd_opt(2026, 12, 27).unwrap();
        terminal.draw(|frame| draw(frame, app, today)).unwrap();
        terminal.backend().to_string()
    }

    #[test]
    fn shows_tasks_filters_and_keys() {
        let mut app = app();
        press(&mut app, "/two\n");
        let screen = screen(&mut app, 70, 8);
        assert!(screen.contains("/two  1 task"), "{screen}");
        assert!(
            screen.contains("2      medium    -           api      Two"),
            "{screen}"
        );
        assert!(!screen.contains("Three"), "{screen}");
        assert!(screen.contains("space done"), "{screen}");
    }

    #[test]
    fn narrow_windows_keep_room_for_the_title() {
        let mut app = app();
        let wide = screen(&mut app, 68, 8);
        assert!(
            wide.contains("PRIORITY  DUE         PROJECT  TITLE"),
            "{wide}"
        );
        let medium = screen(&mut app, 56, 8);
        assert!(medium.contains("PRIORITY  DUE         TITLE"), "{medium}");
        let narrow = screen(&mut app, 30, 8);
        assert!(narrow.contains("ID     TITLE"), "{narrow}");
        assert!(narrow.contains("1      One"), "{narrow}");
    }

    #[test]
    fn a_long_input_scrolls_to_show_what_is_being_typed() {
        let mut app = app();
        press(&mut app, "aA title that is longer than the screen");
        let screen = screen(&mut app, 24, 8);
        assert!(screen.contains("than the screen"), "{screen}");
    }

    #[test]
    fn fits_in_any_window() {
        for keys in ["", "a", "e", "d", "/one"] {
            for (width, height) in [(1, 1), (5, 3), (20, 4), (200, 60)] {
                let mut app = app();
                press(&mut app, keys);
                screen(&mut app, width, height);
            }
        }
    }
}
