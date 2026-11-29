use std::path::Path;

use rusqlite::Connection;

use crate::error::Result;

/// Ordered list of schema migrations. `PRAGMA user_version` records how many
/// have been applied; append new entries, never edit existing ones.
const MIGRATIONS: &[&str] = &[r#"
CREATE TABLE users (
    id             TEXT PRIMARY KEY,          -- local profile id
    email          TEXT,
    name           TEXT,
    picture        TEXT,
    created_at     INTEGER NOT NULL,
    last_login_at  INTEGER NOT NULL
);

CREATE TABLE items (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id       TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    title         TEXT NOT NULL,
    description   TEXT NOT NULL DEFAULT '',
    url           TEXT NOT NULL DEFAULT '',
    notes         TEXT NOT NULL DEFAULT '',
    priority      TEXT NOT NULL DEFAULT 'medium'
                  CHECK (priority IN ('low', 'medium', 'high', 'urgent')),
    status        TEXT NOT NULL DEFAULT 'active'
                  CHECK (status IN ('active', 'completed', 'archived')),
    created_at    INTEGER NOT NULL,
    updated_at    INTEGER NOT NULL,
    completed_at  INTEGER
);
CREATE INDEX idx_items_user_status ON items(user_id, status);

-- An item has at most one *open* reminder (scheduled/sent/notified/failed).
CREATE TABLE reminders (
    id               INTEGER PRIMARY KEY AUTOINCREMENT,
    item_id          INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
    due_at           INTEGER NOT NULL,
    status           TEXT NOT NULL DEFAULT 'scheduled'
                     CHECK (status IN ('scheduled', 'sent', 'notified', 'failed', 'resolved', 'cancelled')),
    attempts         INTEGER NOT NULL DEFAULT 0,
    next_attempt_at  INTEGER,
    last_error       TEXT,
    delivered_at     INTEGER,
    created_at       INTEGER NOT NULL
);
CREATE INDEX idx_reminders_status_due ON reminders(status, due_at);
CREATE INDEX idx_reminders_item ON reminders(item_id);

CREATE TABLE reminder_history (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    item_id      INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
    reminder_id  INTEGER REFERENCES reminders(id) ON DELETE SET NULL,
    event        TEXT NOT NULL,
    detail       TEXT NOT NULL DEFAULT '',
    created_at   INTEGER NOT NULL
);
CREATE INDEX idx_history_item ON reminder_history(item_id, created_at);

-- SMTP password is NOT stored here; it lives in the OS keychain (see secrets.rs).
CREATE TABLE smtp_configs (
    user_id       TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    host          TEXT NOT NULL,
    port          INTEGER NOT NULL,
    security      TEXT NOT NULL CHECK (security IN ('starttls', 'tls', 'none')),
    username      TEXT NOT NULL DEFAULT '',
    from_address  TEXT NOT NULL,
    from_name     TEXT NOT NULL DEFAULT '',
    recipient     TEXT NOT NULL,
    enabled       INTEGER NOT NULL DEFAULT 1,
    updated_at    INTEGER NOT NULL
);

CREATE TABLE app_state (
    key    TEXT PRIMARY KEY,
    value  TEXT NOT NULL
);
"#];

pub fn open(path: &Path) -> Result<Connection> {
    let mut conn = Connection::open(path)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    migrate(&mut conn)?;
    Ok(conn)
}

fn migrate(conn: &mut Connection) -> Result<()> {
    let version: usize = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(version) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", index + 1)?;
        tx.commit()?;
    }
    Ok(())
}

#[cfg(test)]
pub fn open_in_memory() -> Connection {
    let mut conn = Connection::open_in_memory().unwrap();
    conn.pragma_update(None, "foreign_keys", "ON").unwrap();
    migrate(&mut conn).unwrap();
    conn
}
