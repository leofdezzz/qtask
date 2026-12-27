//! SQLite persistence. This is the only module that contains SQL.

mod migrations;

use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use chrono::Utc;
use rusqlite::functions::FunctionFlags;
use rusqlite::types::{Assign, FromSql, FromSqlError, FromSqlResult, ToSql, ValueRef};
use rusqlite::{
    Connection, OptionalExtension, Params, Row, TransactionBehavior, named_params, params,
};

use crate::tags::Tags;
use crate::task::{Filter, NewTask, Priority, ProjectSummary, Task};
use crate::text;

/// The columns `read_task` expects.
const COLUMNS: &str = "id, title, project, priority, due, tags, created_at, completed_at";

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

    pub fn add(&self, task: &NewTask) -> Result<Task> {
        let sql = format!(
            "INSERT INTO tasks (title, project, priority, due, tags, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             RETURNING {COLUMNS}"
        );
        let values = params![
            task.title,
            task.project,
            task.priority,
            task.due,
            task.tags,
            Utc::now()
        ];
        Ok(self.conn.query_row(&sql, values, read_task)?)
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
               AND has_tags(tags, :tags)
               AND matches(
                   title || ' ' || ifnull(project, '') || ' #' || replace(tags, ' ', ' #'),
                   :text
               )
             ORDER BY completed_at IS NOT NULL, priority DESC, due IS NULL, due, id"
        ))?;
        let values = named_params! {
            ":project": filter.project,
            ":priority": filter.priority,
            ":done": filter.done,
            ":tags": filter.tags,
            ":text": filter.text,
        };
        let tasks = query.query_map(values, read_task)?;
        Ok(tasks.collect::<rusqlite::Result<_>>()?)
    }

    /// Saves the editable fields of an existing task.
    pub fn update(&self, task: &Task) -> Result<Task> {
        let sql = format!(
            "UPDATE tasks SET title = ?2, project = ?3, priority = ?4, due = ?5, tags = ?6
             WHERE id = ?1
             RETURNING {COLUMNS}"
        );
        let values = params![
            task.id,
            task.title,
            task.project,
            task.priority,
            task.due,
            task.tags
        ];
        query_task(&self.conn, task.id, &sql, values)
    }

    /// Completes all the tasks, or none if any of them does not exist.
    /// A task that was already done keeps its original completion time.
    pub fn complete(&mut self, ids: &[i64]) -> Result<Vec<Task>> {
        let sql = format!(
            "UPDATE tasks SET completed_at = ifnull(completed_at, ?2)
             WHERE id = ?1
             RETURNING {COLUMNS}"
        );
        let now = Utc::now();
        self.for_all(ids, |conn, id| query_task(conn, id, &sql, params![id, now]))
    }

    /// Marks all the tasks as pending, or none if any of them does not exist.
    pub fn reopen(&mut self, ids: &[i64]) -> Result<Vec<Task>> {
        let sql = format!("UPDATE tasks SET completed_at = NULL WHERE id = ?1 RETURNING {COLUMNS}");
        self.for_all(ids, |conn, id| query_task(conn, id, &sql, [id]))
    }

    /// Deletes all the tasks, or none if any of them does not exist.
    pub fn remove(&mut self, ids: &[i64]) -> Result<Vec<Task>> {
        let sql = format!("DELETE FROM tasks WHERE id = ?1 RETURNING {COLUMNS}");
        self.for_all(ids, |conn, id| query_task(conn, id, &sql, [id]))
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

    /// Applies `operation` to every id inside a single transaction.
    fn for_all(
        &mut self,
        ids: &[i64],
        operation: impl Fn(&Connection, i64) -> Result<Task>,
    ) -> Result<Vec<Task>> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let tasks = ids
            .iter()
            .map(|&id| operation(&tx, id))
            .collect::<Result<_>>()?;
        tx.commit()?;
        Ok(tasks)
    }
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
            tags: Tags::default(),
        }
    }

    fn titles(store: &Store, filter: &Filter) -> Vec<String> {
        let tasks = store.list(filter).unwrap();
        tasks.into_iter().map(|task| task.title).collect()
    }

    #[test]
    fn a_saved_task_reads_back_the_same() {
        let store = Store::in_memory();
        let task = store
            .add(&NewTask {
                title: "Write docs".into(),
                project: Some("web".into()),
                priority: Priority::High,
                due: "2027-01-15".parse().ok(),
                tags: ["docs", "urgent"].into_iter().collect(),
            })
            .unwrap();

        assert_eq!(task.project.as_deref(), Some("web"));
        assert_eq!(task.priority, Priority::High);
        assert_eq!(task.due.unwrap().to_string(), "2027-01-15");
        assert_eq!(task.tags.join(" "), "docs urgent");
        assert!(!task.is_done());
        assert_eq!(store.get(task.id).unwrap(), task);
    }

    #[test]
    fn lists_by_priority_then_due_date() {
        let store = Store::in_memory();
        let add = |title, priority, due: &str| {
            store
                .add(&NewTask {
                    priority,
                    due: due.parse().ok(),
                    ..new_task(title)
                })
                .unwrap()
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
        let done = store.add(&in_project("Done one", "Diseño")).unwrap();
        store.add(&in_project("Pending one", "Diseño")).unwrap();
        store.add(&in_project("Elsewhere", "api")).unwrap();
        store.add(&new_task("No project")).unwrap();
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
        let store = Store::in_memory();
        store
            .add(&NewTask {
                project: Some("api".into()),
                ..new_task("Migración de datos")
            })
            .unwrap();
        store.add(&new_task("Unrelated")).unwrap();

        let filter = Filter {
            text: "migracion API".into(),
            ..Filter::default()
        };
        assert_eq!(titles(&store, &filter), ["Migración de datos"]);
    }

    #[test]
    fn tags_filter_and_can_be_searched() {
        let store = Store::in_memory();
        let add = |title: &str, tags: &[&str]| {
            store
                .add(&NewTask {
                    tags: tags.iter().copied().collect(),
                    ..new_task(title)
                })
                .unwrap()
        };
        add("Both", &["bug", "ui"]);
        add("One", &["bug"]);
        add("Debugger", &[]);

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
        let id = store.add(&new_task("Task")).unwrap().id;
        let first = store.complete(&[id]).unwrap();
        let second = store.complete(&[id]).unwrap();
        assert!(first[0].is_done());
        assert_eq!(first, second);
        assert!(!store.reopen(&[id]).unwrap()[0].is_done());
    }

    #[test]
    fn a_missing_id_cancels_the_whole_operation() {
        let mut store = Store::in_memory();
        let id = store.add(&new_task("Task")).unwrap().id;
        assert!(store.complete(&[id, 99]).is_err());
        assert!(store.remove(&[id, 99]).is_err());
        assert!(!store.get(id).unwrap().is_done());
    }

    #[test]
    fn projects_group_spellings_that_only_differ_in_case() {
        let mut store = Store::in_memory();
        for project in [Some("api"), Some("API"), None] {
            store
                .add(&NewTask {
                    project: project.map(Into::into),
                    ..new_task("Task")
                })
                .unwrap();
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
}
