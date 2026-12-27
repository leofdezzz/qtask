//! Schema versions, tracked in SQLite's own `user_version` field.

use anyhow::{Result, ensure};
use rusqlite::{Connection, TransactionBehavior};

/// Append new steps at the end. Never edit one that has been released: existing
/// databases have already run it and will not run it again.
const MIGRATIONS: &[&str] = &[
    "
    CREATE TABLE tasks (
        id           INTEGER PRIMARY KEY AUTOINCREMENT, -- ids are never reused
        title        TEXT    NOT NULL,
        project      TEXT,
        priority     INTEGER NOT NULL CHECK (priority BETWEEN 1 AND 3),
        due          TEXT,             -- YYYY-MM-DD, local date
        created_at   TEXT    NOT NULL, -- UTC
        completed_at TEXT              -- UTC; NULL while pending
    ) STRICT;
    ",
    // Space separated, which is why a tag cannot contain spaces.
    "ALTER TABLE tasks ADD COLUMN tags TEXT NOT NULL DEFAULT '';",
];

pub fn run(conn: &mut Connection) -> Result<()> {
    let latest = MIGRATIONS.len() as u32;
    if version(conn)? == latest {
        return Ok(());
    }

    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    // Read it again under the lock: another qtask may have just migrated.
    let current = version(&tx)?;
    ensure!(
        current <= latest,
        "the database was created by a newer version of qtask"
    );
    for step in &MIGRATIONS[current as usize..] {
        tx.execute_batch(step)?;
    }
    tx.pragma_update(None, "user_version", latest)?;
    tx.commit()?;
    Ok(())
}

fn version(conn: &Connection) -> rusqlite::Result<u32> {
    conn.pragma_query_value(None, "user_version", |row| row.get(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn running_twice_changes_nothing() {
        let mut conn = Connection::open_in_memory().unwrap();
        run(&mut conn).unwrap();
        run(&mut conn).unwrap();
        assert_eq!(version(&conn).unwrap(), MIGRATIONS.len() as u32);
    }

    #[test]
    fn upgrading_keeps_the_existing_tasks() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(MIGRATIONS[0]).unwrap();
        conn.pragma_update(None, "user_version", 1).unwrap();
        conn.execute_batch(
            "INSERT INTO tasks (title, priority, created_at) VALUES ('Old', 2, '2026-01-01')",
        )
        .unwrap();

        run(&mut conn).unwrap();

        let old: (String, String) = conn
            .query_row("SELECT title, tags FROM tasks", [], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .unwrap();
        assert_eq!(old, ("Old".into(), String::new()));
    }

    #[test]
    fn refuses_a_database_from_the_future() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "user_version", 999).unwrap();
        assert!(run(&mut conn).is_err());
    }
}
