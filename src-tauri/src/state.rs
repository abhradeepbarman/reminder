use std::sync::{Mutex, MutexGuard};

use rusqlite::Connection;

/// The app is single-user; all data belongs to this built-in local profile.
/// The `user_id` columns are kept so profiles could be added later.
pub const LOCAL_USER: &str = "local";

pub struct AppState {
    db: Mutex<Connection>,
    /// Wakes the scheduler early (e.g. for "Send now").
    pub wake: tokio::sync::Notify,
}

impl AppState {
    pub fn new(conn: Connection) -> Self {
        Self { db: Mutex::new(conn), wake: tokio::sync::Notify::new() }
    }

    pub fn db(&self) -> MutexGuard<'_, Connection> {
        // A panic while holding the lock leaves SQLite itself consistent, so recover.
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }
}

pub fn now() -> i64 {
    chrono::Utc::now().timestamp()
}
