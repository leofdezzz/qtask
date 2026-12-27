//! SQLite persistence. This is the only module that contains SQL.

mod migrations;

use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use chrono::{Local, NaiveDate, Utc};
use rusqlite::functions::FunctionFlags;
use rusqlite::types::{Assign, FromSql, FromSqlError, FromSqlResult, ToSql, ValueRef};
use rusqlite::{
    Connection, OptionalExtension, Params, Row, Transaction, TransactionBehavior, named_params,
    params,
};

use crate::repeat::Repeat;
use crate::tags::Tags;
use crate::task::{Filter, NewTask, Priority, ProjectSummary, Task, Time};
use crate::text;

/// The columns `read_task` expects.
const COLUMNS: &str =
    "id, title, project, priority, due, time, repeat, tags, created_at, completed_at";
/// How many changes can be undone, one after another.
const UNDO_STEPS: i64 = 100;

/// The tasks that were completed, and the ones that take over if they repeat.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Completed {
    pub tasks: Vec<Task>,
    pub next: Vec<Task>,
}

/// The change that was reverted, and the tasks as they are now (or were, if they are gone).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Undone {
    pub action: Action,
    pub tasks: Vec<Task>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Added,
    Completed,
    Reopened,
    Updated,
    Deleted,
}

impl Action {
    const ALL: [Self; 5] = [
        Self::Added,
        Self::Completed,
        Self::Reopened,
        Self::Updated,
        Self::Deleted,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Completed => "completed",
            Self::Reopened => "reopened",
            Self::Updated => "updated",
            Self::Deleted => "deleted",
        }
    }
}

pub struct Store {
    conn: Connection,
}

impl Store {
    /// Opens the database, creating the file and its folder when missing.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
        }
        Connection::open(path)
            .map_err(Into::into)
            .and_then(Self::new)
            .with_context(|| format!("cannot open {}", path.display()))
    }

    #[cfg(test)]
    pub fn in_memory() -> Self {
        Self::new(Connection::open_in_memory().unwrap()).unwrap()
    }

    fn new(mut conn: Connection) -> Result<Self> {
        migrations::run(&mut conn)?;
        register_text_functions(&conn)?;
        Ok(Self { conn })
    }

    pub fn add(&mut self, tasks: &[NewTask]) -> Result<Vec<Task>> {
        self.change(Action::Added, |step| {
            tasks.iter().map(|task| step.insert(task)).collect()
        })
    }

    pub fn get(&self, id: i64) -> Result<Task> {
        let sql = format!("SELECT {COLUMNS} FROM tasks WHERE id = ?1");
        query_task(&self.conn, id, &sql, [id])
    }

    /// Pending tasks first, then by priority and due date, with undated tasks last.
    pub fn list(&self, filter: &Filter) -> Result<Vec<Task>> {
        let mut query = self.conn.prepare(&format!(
            "SELECT {COLUMNS} FROM tasks
             WHERE (:project IS NULL OR fold(project) = fold(:project))
               AND (:priority IS NULL OR priority = :priority)
               AND (:done IS NULL OR (completed_at IS NOT NULL) = :done)
               AND (:due_by IS NULL OR due <= :due_by)
               AND has_tags(tags, :tags)
               AND matches(
                   title || ' ' || ifnull(project, '') || ' #' || replace(tags, ' ', ' #'),
                   :text
               )
             ORDER BY completed_at IS NOT NULL, priority DESC, due IS NULL, due, time, id"
        ))?;
        let values = named_params! {
            ":project": filter.project,
            ":priority": filter.priority,
            ":done": filter.done,
            ":due_by": filter.due_by,
            ":tags": filter.tags,
            ":text": filter.text,
        };
        let tasks = query.query_map(values, read_task)?;
        Ok(tasks.collect::<rusqlite::Result<_>>()?)
    }

    /// Saves the editable fields of an existing task.
    pub fn update(&mut self, task: &Task) -> Result<Task> {
        self.change(Action::Updated, |step| step.update(task))
    }

    /// Completes all the tasks, or none if any of them does not exist.
    /// A task that was already done keeps its original completion time.
    pub fn complete(&mut self, ids: &[i64]) -> Result<Completed> {
        let now = Utc::now();
        let today = Local::now().date_naive();
        self.change(Action::Completed, |step| {
            let mut completed = Completed::default();
            for &id in ids {
                let task = step.take(id)?;
                if !task.is_done()
                    && let Some((repeat, due)) = task.repeat.zip(task.due)
                {
                    completed.next.push(step.insert(&NewTask {
                        title: task.title,
                        project: task.project,
                        priority: task.priority,
                        due: repeat.next(due, today),
                        time: task.time,
                        repeat: Some(repeat),
                        tags: task.tags,
                    })?);
                }
                // The repetition goes on in the new task.
                let sql = format!(
                    "UPDATE tasks SET
                         repeat = iif(completed_at IS NULL, NULL, repeat),
                         completed_at = ifnull(completed_at, ?2)
                     WHERE id = ?1
                     RETURNING {COLUMNS}"
                );
                let task = step.tx.query_row(&sql, params![id, now], read_task)?;
                completed.tasks.push(task);
            }
            Ok(completed)
        })
    }

    /// Marks all the tasks as pending, or none if any of them does not exist.
    pub fn reopen(&mut self, ids: &[i64]) -> Result<Vec<Task>> {
        let sql = format!("UPDATE tasks SET completed_at = NULL WHERE id = ?1 RETURNING {COLUMNS}");
        self.change(Action::Reopened, |step| step.for_all(ids, &sql))
    }

    /// Deletes all the tasks, or none if any of them does not exist.
    pub fn remove(&mut self, ids: &[i64]) -> Result<Vec<Task>> {
        let sql = format!("DELETE FROM tasks WHERE id = ?1 RETURNING {COLUMNS}");
        self.change(Action::Deleted, |step| step.for_all(ids, &sql))
    }

    /// Reverts the last change, whoever made it, and tells what it was. `None` if there is none.
    pub fn undo(&mut self) -> Result<Option<Undone>> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let rows: Vec<(i64, Action, i64, Option<String>)> = tx
            .prepare(
                "SELECT step, action, task_id, before FROM undo
                 WHERE step = (SELECT max(step) FROM undo)
                 ORDER BY rowid",
            )?
            .query_map([], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let Some(&(step, action, ..)) = rows.first() else {
            return Ok(None);
        };

        let mut tasks = Vec::new();
        // Backwards, in case the same task changed twice in one step.
        for (.., id, before) in rows.iter().rev() {
            let current = tx
                .query_row(
                    &format!("DELETE FROM tasks WHERE id = ?1 RETURNING {COLUMNS}"),
                    [id],
                    read_task,
                )
                .optional()?;
            match before {
                Some(before) => {
                    let task: Task = serde_json::from_str(before)?;
                    restore(&tx, &task)?;
                    tasks.push(task);
                }
                // The next task of a repetition is not worth a mention.
                None if action == Action::Added => tasks.extend(current),
                None => {}
            }
        }
        tasks.reverse();
        tx.execute("DELETE FROM undo WHERE step = ?1", [step])?;
        tx.commit()?;
        Ok(Some(Undone { action, tasks }))
    }

    pub fn projects(&self) -> Result<Vec<ProjectSummary>> {
        let mut query = self.conn.prepare(
            "SELECT min(project), count(*) - count(completed_at), count(completed_at)
             FROM tasks
             GROUP BY fold(project)
             ORDER BY project IS NULL, fold(project)",
        )?;
        let projects = query.query_map([], |row| {
            Ok(ProjectSummary {
                name: row.get(0)?,
                pending: row.get(1)?,
                done: row.get(2)?,
            })
        })?;
        Ok(projects.collect::<rusqlite::Result<_>>()?)
    }

    /// Every tag in use, the most common first.
    pub fn tags(&self) -> Result<Vec<String>> {
        let mut query = self
            .conn
            .prepare("SELECT tags FROM tasks WHERE tags != ''")?;
        let rows = query.query_map([], |row| row.get::<_, Tags>(0))?;
        let mut counts: Vec<(String, usize)> = Vec::new();
        for tags in rows {
            for tag in tags?.iter() {
                match counts
                    .iter_mut()
                    .find(|(other, _)| text::fold(other) == text::fold(tag))
                {
                    Some((_, count)) => *count += 1,
                    None => counts.push((tag.to_owned(), 1)),
                }
            }
        }
        counts.sort_by(|(a, more), (b, less)| less.cmp(more).then_with(|| a.cmp(b)));
        Ok(counts.into_iter().map(|(tag, _)| tag).collect())
    }

    /// A number that is different after any change made by another process or connection.
    pub fn version(&self) -> Result<i64> {
        Ok(self
            .conn
            .pragma_query_value(None, "data_version", |row| row.get(0))?)
    }

    /// Runs `operation` in a transaction that can be undone as a whole.
    fn change<T>(
        &mut self,
        action: Action,
        operation: impl FnOnce(&Step) -> Result<T>,
    ) -> Result<T> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let number = tx.query_row("SELECT ifnull(max(step), 0) + 1 FROM undo", [], |row| {
            row.get(0)
        })?;
        let step = Step { tx, number, action };
        let result = operation(&step)?;
        let oldest = number - UNDO_STEPS;
        step.tx
            .execute("DELETE FROM undo WHERE step <= ?1", [oldest])?;
        step.tx.commit()?;
        Ok(result)
    }
}

/// A change in progress. Everything it touches is written down first.
struct Step<'a> {
    tx: Transaction<'a>,
    number: i64,
    action: Action,
}

impl Step<'_> {
    fn remember(&self, id: i64, before: Option<&Task>) -> Result<()> {
        let before = before.map(serde_json::to_string).transpose()?;
        self.tx.execute(
            "INSERT INTO undo (step, action, task_id, before) VALUES (?1, ?2, ?3, ?4)",
            params![self.number, self.action, id, before],
        )?;
        Ok(())
    }

    /// Reads a task that is about to change.
    fn take(&self, id: i64) -> Result<Task> {
        let sql = format!("SELECT {COLUMNS} FROM tasks WHERE id = ?1");
        let task = query_task(&self.tx, id, &sql, [id])?;
        self.remember(id, Some(&task))?;
        Ok(task)
    }

    fn insert(&self, task: &NewTask) -> Result<Task> {
        let sql = format!(
            "INSERT INTO tasks (title, project, priority, due, time, repeat, tags, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             RETURNING {COLUMNS}"
        );
        let (time, repeat) = with_due(task.due, task.time, task.repeat);
        let values = params![
            task.title,
            task.project,
            task.priority,
            task.due,
            time,
            repeat,
            task.tags,
            Utc::now()
        ];
        let task = self.tx.query_row(&sql, values, read_task)?;
        self.remember(task.id, None)?;
        Ok(task)
    }

    fn update(&self, task: &Task) -> Result<Task> {
        self.take(task.id)?;
        let sql = format!(
            "UPDATE tasks
             SET title = ?2, project = ?3, priority = ?4, due = ?5, time = ?6, repeat = ?7, tags = ?8
             WHERE id = ?1
             RETURNING {COLUMNS}"
        );
        let (time, repeat) = with_due(task.due, task.time, task.repeat);
        let values = params![
            task.id,
            task.title,
            task.project,
            task.priority,
            task.due,
            time,
            repeat,
            task.tags
        ];
        Ok(self.tx.query_row(&sql, values, read_task)?)
    }

    fn for_all(&self, ids: &[i64], sql: &str) -> Result<Vec<Task>> {
        ids.iter()
            .map(|&id| {
                self.take(id)?;
                Ok(self.tx.query_row(sql, [id], read_task)?)
            })
            .collect()
    }
}

/// A time or a repetition mean nothing without a date.
fn with_due(
    due: Option<NaiveDate>,
    time: Option<Time>,
    repeat: Option<Repeat>,
) -> (Option<Time>, Option<Repeat>) {
    match due {
        Some(due) => (time, repeat.map(|repeat| repeat.starting(due))),
        None => (None, None),
    }
}

/// Puts back a task exactly as it was, id included.
fn restore(conn: &Connection, task: &Task) -> Result<()> {
    conn.execute(
        &format!("INSERT INTO tasks ({COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)"),
        params![
            task.id,
            task.title,
            task.project,
            task.priority,
            task.due,
            task.time,
            task.repeat,
            task.tags,
            task.created_at,
            task.completed_at
        ],
    )?;
    Ok(())
}

/// Runs a query that returns the task `id`, or fails if there is no such task.
fn query_task(conn: &Connection, id: i64, sql: &str, values: impl Params) -> Result<Task> {
    conn.query_row(sql, values, read_task)
        .optional()?
        .with_context(|| format!("task #{id} does not exist"))
}

fn read_task(row: &Row) -> rusqlite::Result<Task> {
    Ok(Task {
        id: row.get("id")?,
        title: row.get("title")?,
        project: row.get("project")?,
        priority: row.get("priority")?,
        due: row.get("due")?,
        time: row.get("time")?,
        repeat: row.get("repeat")?,
        tags: row.get("tags")?,
        created_at: row.get("created_at")?,
        completed_at: row.get("completed_at")?,
    })
}

/// SQLite only ignores case for ASCII, so the comparisons are done in Rust.
fn register_text_functions(conn: &Connection) -> rusqlite::Result<()> {
    let flags = FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC;
    conn.create_scalar_function("fold", 1, flags, |ctx| {
        let value: Option<String> = ctx.get(0)?;
        Ok(value.map(|value| text::fold(&value)))
    })?;
    conn.create_scalar_function("has_tags", 2, flags, |ctx| {
        Ok(ctx.get::<Tags>(0)?.contains_all(&ctx.get::<Tags>(1)?))
    })?;
    conn.create_scalar_function("matches", 2, flags, |ctx| {
        Ok(text::matches(
            &ctx.get::<String>(0)?,
            &ctx.get::<String>(1)?,
        ))
    })
}

impl ToSql for Tags {
    fn to_sql(&self, target: Assign) -> rusqlite::Result<()> {
        self.join(" ").to_sql(target)
    }
}

impl FromSql for Tags {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        Ok(value.as_str()?.split_whitespace().collect())
    }
}

impl ToSql for Action {
    fn to_sql(&self, target: Assign) -> rusqlite::Result<()> {
        self.name().to_sql(target)
    }
}

impl FromSql for Action {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        let name = value.as_str()?;
        let action = Self::ALL.into_iter().find(|action| action.name() == name);
        action.ok_or(FromSqlError::InvalidType)
    }
}

impl ToSql for Time {
    fn to_sql(&self, target: Assign) -> rusqlite::Result<()> {
        self.to_string().to_sql(target)
    }
}

impl FromSql for Time {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        value
            .as_str()?
            .parse()
            .map_err(|_| FromSqlError::InvalidType)
    }
}

impl ToSql for Repeat {
    fn to_sql(&self, target: Assign) -> rusqlite::Result<()> {
        self.to_string().to_sql(target)
    }
}

impl FromSql for Repeat {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        value
            .as_str()?
            .parse()
            .map_err(|_| FromSqlError::InvalidType)
    }
}

/// Stored as a number so that SQL can sort by it.
impl ToSql for Priority {
    fn to_sql(&self, target: Assign) -> rusqlite::Result<()> {
        target.assign_int(match self {
            Priority::Low => 1,
            Priority::Medium => 2,
            Priority::High => 3,
        })
    }
}

impl FromSql for Priority {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        match value.as_i64()? {
            1 => Ok(Priority::Low),
            2 => Ok(Priority::Medium),
            3 => Ok(Priority::High),
            other => Err(FromSqlError::OutOfRange(other)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new_task(title: &str) -> NewTask {
        NewTask {
            title: title.into(),
            project: None,
            priority: Priority::Medium,
            due: None,
            time: None,
            repeat: None,
            tags: Tags::default(),
        }
    }

    fn add(store: &mut Store, task: NewTask) -> Task {
        store.add(&[task]).unwrap().remove(0)
    }

    fn titles(store: &Store, filter: &Filter) -> Vec<String> {
        let tasks = store.list(filter).unwrap();
        tasks.into_iter().map(|task| task.title).collect()
    }

    #[test]
    fn a_saved_task_reads_back_the_same() {
        let mut store = Store::in_memory();
        let task = add(
            &mut store,
            NewTask {
                title: "Write docs".into(),
                project: Some("web".into()),
                priority: Priority::High,
                due: "2027-01-15".parse().ok(),
                time: "16:00".parse().ok(),
                repeat: "2w".parse().ok(),
                tags: ["docs", "urgent"].into_iter().collect(),
            },
        );

        assert_eq!(task.project.as_deref(), Some("web"));
        assert_eq!(task.priority, Priority::High);
        assert_eq!(task.due.unwrap().to_string(), "2027-01-15");
        assert_eq!(task.time.unwrap().to_string(), "16:00");
        assert_eq!(task.repeat.unwrap().to_string(), "2w");
        assert_eq!(task.tags.join(" "), "docs urgent");
        assert!(!task.is_done());
        assert_eq!(store.get(task.id).unwrap(), task);
    }

    #[test]
    fn lists_by_priority_then_due_date() {
        let mut store = Store::in_memory();
        let mut add = |title, priority, due: &str| {
            add(
                &mut store,
                NewTask {
                    priority,
                    due: due.parse().ok(),
                    ..new_task(title)
                },
            )
        };
        add("low", Priority::Low, "2027-01-01");
        add("high undated", Priority::High, "");
        add("high later", Priority::High, "2027-02-01");
        add("high sooner", Priority::High, "2027-01-01");

        assert_eq!(
            titles(&store, &Filter::default()),
            ["high sooner", "high later", "high undated", "low"]
        );
    }

    #[test]
    fn filters_combine() {
        let mut store = Store::in_memory();
        let in_project = |title: &str, project: &str| NewTask {
            project: Some(project.into()),
            ..new_task(title)
        };
        let done = add(&mut store, in_project("Done one", "Diseño"));
        add(&mut store, in_project("Pending one", "Diseño"));
        add(&mut store, in_project("Elsewhere", "api"));
        add(&mut store, new_task("No project"));
        store.complete(&[done.id]).unwrap();

        let filter = Filter {
            project: Some("DISEÑO".into()),
            done: Some(false),
            ..Filter::default()
        };
        assert_eq!(titles(&store, &filter), ["Pending one"]);
    }

    #[test]
    fn text_search_covers_title_and_project() {
        let mut store = Store::in_memory();
        let task = NewTask {
            project: Some("api".into()),
            ..new_task("Migración de datos")
        };
        add(&mut store, task);
        add(&mut store, new_task("Unrelated"));

        let filter = Filter {
            text: "migracion API".into(),
            ..Filter::default()
        };
        assert_eq!(titles(&store, &filter), ["Migración de datos"]);
    }

    #[test]
    fn tags_filter_and_can_be_searched() {
        let mut store = Store::in_memory();
        let mut add = |title: &str, tags: &[&str]| {
            add(
                &mut store,
                NewTask {
                    tags: tags.iter().copied().collect(),
                    ..new_task(title)
                },
            )
        };
        add("Both", &["bug", "ui"]);
        add("One", &["bug"]);
        add("Debugger", &[]);
        assert_eq!(store.tags().unwrap(), ["bug", "ui"]);

        let by_tags = |tags: &[&str]| Filter {
            tags: tags.iter().copied().collect(),
            ..Filter::default()
        };
        assert_eq!(titles(&store, &by_tags(&["BUG"])), ["Both", "One"]);
        assert_eq!(titles(&store, &by_tags(&["ui", "bug"])), ["Both"]);

        let by_text = |text: &str| Filter {
            text: text.into(),
            ..Filter::default()
        };
        assert_eq!(titles(&store, &by_text("bug")).len(), 3);
        assert_eq!(titles(&store, &by_text("#bug")), ["Both", "One"]);
    }

    #[test]
    fn completing_twice_keeps_the_first_date() {
        let mut store = Store::in_memory();
        let id = add(&mut store, new_task("Task")).id;
        let first = store.complete(&[id]).unwrap();
        let second = store.complete(&[id]).unwrap();
        assert!(first.tasks[0].is_done());
        assert_eq!(first, second);
        assert!(!store.reopen(&[id]).unwrap()[0].is_done());
    }

    #[test]
    fn a_missing_id_cancels_the_whole_operation() {
        let mut store = Store::in_memory();
        let id = add(&mut store, new_task("Task")).id;
        assert!(store.complete(&[id, 99]).is_err());
        assert!(store.remove(&[id, 99]).is_err());
        assert!(!store.get(id).unwrap().is_done());
    }

    #[test]
    fn projects_group_spellings_that_only_differ_in_case() {
        let mut store = Store::in_memory();
        for project in [Some("api"), Some("API"), None] {
            let task = NewTask {
                project: project.map(Into::into),
                ..new_task("Task")
            };
            add(&mut store, task);
        }
        store.complete(&[1]).unwrap();

        let summary = |name: Option<&str>, pending, done| ProjectSummary {
            name: name.map(Into::into),
            pending,
            done,
        };
        assert_eq!(
            store.projects().unwrap(),
            [summary(Some("API"), 1, 1), summary(None, 1, 0)]
        );
    }

    fn repeating(title: &str, repeat: &str) -> NewTask {
        NewTask {
            due: Some(Local::now().date_naive()),
            repeat: repeat.parse().ok(),
            ..new_task(title)
        }
    }

    #[test]
    fn completing_a_repeating_task_leaves_the_next_one() {
        let mut store = Store::in_memory();
        let task = add(&mut store, repeating("Water plants", "1d"));
        let completed = store.complete(&[task.id]).unwrap();
        let [next] = &completed.next[..] else {
            panic!("{completed:?}");
        };
        assert_eq!(next.due, task.due.unwrap().succ_opt());
        assert_eq!(next.repeat, task.repeat);
        assert_eq!(completed.tasks[0].repeat, None);

        // Doing it again must not add another one.
        assert!(store.complete(&[task.id]).unwrap().next.is_empty());
        store.undo().unwrap();

        let undone = store.undo().unwrap().unwrap();
        assert_eq!(undone.action, Action::Completed);
        assert_eq!(undone.tasks, std::slice::from_ref(&task));
        assert_eq!(store.list(&Filter::default()).unwrap(), [task]);
    }

    #[test]
    fn every_change_can_be_undone_in_order() {
        let mut store = Store::in_memory();
        assert_eq!(store.undo().unwrap(), None);
        let all = |store: &Store| store.list(&Filter::default()).unwrap();

        let first = add(&mut store, new_task("First"));
        let second = add(&mut store, new_task("Second"));
        let start = all(&store);
        let renamed = Task {
            title: "Renamed".into(),
            ..first.clone()
        };
        store.update(&renamed).unwrap();
        store.complete(&[second.id]).unwrap();
        store.reopen(&[second.id]).unwrap();
        store.remove(&[first.id, second.id]).unwrap();
        assert!(all(&store).is_empty());

        for action in [
            Action::Deleted,
            Action::Reopened,
            Action::Completed,
            Action::Updated,
        ] {
            assert_eq!(store.undo().unwrap().unwrap().action, action);
        }
        assert_eq!(all(&store), start);

        let undone = store.undo().unwrap().unwrap();
        assert_eq!((undone.action, undone.tasks), (Action::Added, vec![second]));
        assert_eq!(all(&store), [first]);
    }

    #[test]
    fn a_failed_change_leaves_nothing_to_undo() {
        let mut store = Store::in_memory();
        add(&mut store, new_task("Task"));
        assert!(store.remove(&[1, 99]).is_err());
        assert_eq!(store.undo().unwrap().unwrap().action, Action::Added);
    }

    #[test]
    fn without_a_date_there_is_no_time_or_repetition() {
        let mut store = Store::in_memory();
        let task = add(
            &mut store,
            NewTask {
                due: None,
                time: "16:00".parse().ok(),
                ..repeating("Task", "1d")
            },
        );
        assert_eq!((task.time, task.repeat), (None, None));
    }
}
