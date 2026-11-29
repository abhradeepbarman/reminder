//! SQLite data access. All item/reminder functions are scoped by `user_id`.
//!
//! Reminder lifecycle:
//!   scheduled ──due──▶ sent | notified | failed   (still "open": awaiting user action)
//!   any open  ──user──▶ resolved | cancelled       (closed)
//! An item has at most one open reminder at a time.

use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::error::{AppError, Result};
use crate::models::*;

const OPEN_STATUSES: &str = "('scheduled', 'sent', 'notified', 'failed')";
const PRIORITIES: [&str; 4] = ["low", "medium", "high", "urgent"];
const ITEM_STATUSES: [&str; 3] = ["active", "completed", "archived"];

pub const MAX_ATTEMPTS: i64 = 3;
const RETRY_BACKOFF_SECS: i64 = 5 * 60;

// ---------------------------------------------------------------- users

/// Creates the profile row that items and SMTP settings hang off, if missing.
pub fn ensure_user(conn: &Connection, id: &str, now: i64) -> Result<()> {
    conn.execute(
        "INSERT INTO users (id, created_at, last_login_at) VALUES (?1, ?2, ?2)
         ON CONFLICT(id) DO UPDATE SET last_login_at = excluded.last_login_at",
        params![id, now],
    )?;
    Ok(())
}

// ---------------------------------------------------------------- items

fn validate_item(input: &ItemInput) -> Result<ItemInput> {
    let title = input.title.trim();
    if title.is_empty() {
        return Err(AppError::Validation("Title is required.".into()));
    }
    if title.chars().count() > 200 {
        return Err(AppError::Validation("Title must be 200 characters or fewer.".into()));
    }
    if !PRIORITIES.contains(&input.priority.as_str()) {
        return Err(AppError::Validation("Invalid priority.".into()));
    }
    let url = input.url.trim();
    if !url.is_empty() {
        let parsed = url::Url::parse(url)
            .map_err(|_| AppError::Validation("Reference URL is not a valid URL.".into()))?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err(AppError::Validation("Reference URL must start with http:// or https://.".into()));
        }
    }
    Ok(ItemInput {
        title: title.to_owned(),
        description: input.description.trim().to_owned(),
        url: url.to_owned(),
        notes: input.notes.trim().to_owned(),
        priority: input.priority.clone(),
    })
}

const ITEM_SELECT: &str = "
    SELECT i.id, i.title, i.description, i.url, i.notes, i.priority, i.status,
           i.created_at, i.updated_at, i.completed_at,
           r.id, r.due_at, r.status, r.attempts, r.last_error, r.delivered_at
    FROM items i
    LEFT JOIN reminders r
           ON r.item_id = i.id AND r.status IN ('scheduled', 'sent', 'notified', 'failed')
    WHERE i.user_id = ?1";

fn row_to_item(row: &Row, now: i64) -> rusqlite::Result<ItemView> {
    let status: String = row.get(6)?;
    let reminder = match row.get::<_, Option<i64>>(10)? {
        Some(id) => Some(ReminderView {
            id,
            due_at: row.get(11)?,
            status: row.get(12)?,
            attempts: row.get(13)?,
            last_error: row.get(14)?,
            delivered_at: row.get(15)?,
        }),
        None => None,
    };
    let state = match (status.as_str(), &reminder) {
        ("completed", _) => ItemState::Completed,
        ("archived", _) => ItemState::Archived,
        (_, Some(r)) if r.status == "scheduled" && r.due_at > now => ItemState::Upcoming,
        (_, Some(_)) => ItemState::Overdue,
        (_, None) => ItemState::Pending,
    };
    Ok(ItemView {
        id: row.get(0)?,
        title: row.get(1)?,
        description: row.get(2)?,
        url: row.get(3)?,
        notes: row.get(4)?,
        priority: row.get(5)?,
        status,
        state,
        created_at: row.get(7)?,
        updated_at: row.get(8)?,
        completed_at: row.get(9)?,
        reminder,
    })
}

pub fn list_items(conn: &Connection, user_id: &str, now: i64) -> Result<Vec<ItemView>> {
    let sql = format!("{ITEM_SELECT} ORDER BY COALESCE(r.due_at, i.updated_at) ASC, i.id ASC");
    let mut stmt = conn.prepare(&sql)?;
    let items = stmt
        .query_map([user_id], |r| row_to_item(r, now))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(items)
}

pub fn get_item(conn: &Connection, user_id: &str, item_id: i64, now: i64) -> Result<ItemView> {
    let sql = format!("{ITEM_SELECT} AND i.id = ?2");
    conn.query_row(&sql, params![user_id, item_id], |r| row_to_item(r, now))
        .optional()?
        .ok_or(AppError::NotFound)
}

fn item_status(conn: &Connection, user_id: &str, item_id: i64) -> Result<String> {
    conn.query_row(
        "SELECT status FROM items WHERE id = ?1 AND user_id = ?2",
        params![item_id, user_id],
        |r| r.get(0),
    )
    .optional()?
    .ok_or(AppError::NotFound)
}

fn add_history(
    conn: &Connection,
    item_id: i64,
    reminder_id: Option<i64>,
    event: &str,
    detail: &str,
    now: i64,
) -> Result<()> {
    conn.execute(
        "INSERT INTO reminder_history (item_id, reminder_id, event, detail, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![item_id, reminder_id, event, detail, now],
    )?;
    Ok(())
}

/// Closes the item's open reminder (if any). Never-fired reminders become
/// `cancelled`; fired ones become `resolved`. Returns the closed reminder id.
fn close_open_reminder(conn: &Connection, item_id: i64) -> Result<Option<i64>> {
    let open: Option<i64> = conn
        .query_row(
            &format!("SELECT id FROM reminders WHERE item_id = ?1 AND status IN {OPEN_STATUSES}"),
            [item_id],
            |r| r.get(0),
        )
        .optional()?;
    conn.execute(
        &format!(
            "UPDATE reminders
             SET status = CASE WHEN status = 'scheduled' THEN 'cancelled' ELSE 'resolved' END
             WHERE item_id = ?1 AND status IN {OPEN_STATUSES}"
        ),
        [item_id],
    )?;
    Ok(open)
}

fn insert_reminder(conn: &Connection, item_id: i64, due_at: i64, now: i64) -> Result<i64> {
    conn.execute(
        "INSERT INTO reminders (item_id, due_at, status, created_at) VALUES (?1, ?2, 'scheduled', ?3)",
        params![item_id, due_at, now],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn create_item(
    conn: &mut Connection,
    user_id: &str,
    input: &ItemInput,
    remind_at: Option<i64>,
    now: i64,
) -> Result<i64> {
    let input = validate_item(input)?;
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT INTO items (user_id, title, description, url, notes, priority, status, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'active', ?7, ?7)",
        params![user_id, input.title, input.description, input.url, input.notes, input.priority, now],
    )?;
    let item_id = tx.last_insert_rowid();
    add_history(&tx, item_id, None, "created", "", now)?;
    if let Some(due) = remind_at {
        let rid = insert_reminder(&tx, item_id, due, now)?;
        add_history(&tx, item_id, Some(rid), "scheduled", &due.to_string(), now)?;
    }
    tx.commit()?;
    Ok(item_id)
}

pub fn update_item(conn: &Connection, user_id: &str, item_id: i64, input: &ItemInput, now: i64) -> Result<()> {
    let input = validate_item(input)?;
    let changed = conn.execute(
        "UPDATE items SET title = ?1, description = ?2, url = ?3, notes = ?4, priority = ?5, updated_at = ?6
         WHERE id = ?7 AND user_id = ?8",
        params![input.title, input.description, input.url, input.notes, input.priority, now, item_id, user_id],
    )?;
    if changed == 0 {
        return Err(AppError::NotFound);
    }
    add_history(conn, item_id, None, "edited", "", now)?;
    Ok(())
}

pub fn delete_item(conn: &Connection, user_id: &str, item_id: i64) -> Result<()> {
    let changed = conn.execute("DELETE FROM items WHERE id = ?1 AND user_id = ?2", params![item_id, user_id])?;
    if changed == 0 {
        return Err(AppError::NotFound);
    }
    Ok(())
}

pub fn set_item_status(conn: &mut Connection, user_id: &str, item_id: i64, status: &str, now: i64) -> Result<()> {
    if !ITEM_STATUSES.contains(&status) {
        return Err(AppError::Validation("Invalid status.".into()));
    }
    let tx = conn.transaction()?;
    let current = item_status(&tx, user_id, item_id)?;
    if current == status {
        return Ok(());
    }
    let closed = if status == "active" { None } else { close_open_reminder(&tx, item_id)? };
    let completed_at = (status == "completed").then_some(now);
    tx.execute(
        "UPDATE items SET status = ?1, completed_at = ?2, updated_at = ?3 WHERE id = ?4",
        params![status, completed_at, now, item_id],
    )?;
    let event = match status {
        "completed" => "completed",
        "archived" => "archived",
        _ => "reopened",
    };
    add_history(&tx, item_id, closed, event, "", now)?;
    tx.commit()?;
    Ok(())
}

/// Schedules the next reminder, replacing any open one. Reopens completed or
/// archived items, since asking to be reminded implies the item is not done.
/// `due_at` comes from `schedule::resolve`, which validates it.
pub fn schedule_reminder(conn: &mut Connection, user_id: &str, item_id: i64, due_at: i64, now: i64) -> Result<()> {
    let tx = conn.transaction()?;
    let current = item_status(&tx, user_id, item_id)?;
    let replaced = close_open_reminder(&tx, item_id)?;
    if current != "active" {
        tx.execute(
            "UPDATE items SET status = 'active', completed_at = NULL, updated_at = ?1 WHERE id = ?2",
            params![now, item_id],
        )?;
        add_history(&tx, item_id, None, "reopened", "", now)?;
    }
    let rid = insert_reminder(&tx, item_id, due_at, now)?;
    let event = if replaced.is_some() { "rescheduled" } else { "scheduled" };
    add_history(&tx, item_id, Some(rid), event, &due_at.to_string(), now)?;
    tx.execute("UPDATE items SET updated_at = ?1 WHERE id = ?2", params![now, item_id])?;
    tx.commit()?;
    Ok(())
}

/// User acknowledged the reminder but the item is not done and needs no new reminder yet.
pub fn mark_pending(conn: &mut Connection, user_id: &str, item_id: i64, now: i64) -> Result<()> {
    let tx = conn.transaction()?;
    let current = item_status(&tx, user_id, item_id)?;
    let closed = close_open_reminder(&tx, item_id)?;
    tx.execute(
        "UPDATE items SET status = 'active', completed_at = NULL, updated_at = ?1 WHERE id = ?2",
        params![now, item_id],
    )?;
    if current != "active" {
        add_history(&tx, item_id, None, "reopened", "", now)?;
    }
    add_history(&tx, item_id, closed, "marked_pending", "", now)?;
    tx.commit()?;
    Ok(())
}

pub fn history(conn: &Connection, user_id: &str, item_id: i64) -> Result<Vec<HistoryEntry>> {
    item_status(conn, user_id, item_id)?; // ownership check
    let mut stmt = conn.prepare(
        "SELECT id, reminder_id, event, detail, created_at FROM reminder_history
         WHERE item_id = ?1 ORDER BY created_at DESC, id DESC",
    )?;
    let rows = stmt
        .query_map([item_id], |r| {
            Ok(HistoryEntry {
                id: r.get(0)?,
                reminder_id: r.get(1)?,
                event: r.get(2)?,
                detail: r.get(3)?,
                created_at: r.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

// ---------------------------------------------------------------- scheduler

pub fn due_reminders(conn: &Connection, now: i64) -> Result<Vec<DueReminder>> {
    let mut stmt = conn.prepare(
        "SELECT r.id, r.item_id, i.user_id, r.attempts, r.due_at,
                i.title, i.description, i.url, i.notes, i.priority
         FROM reminders r JOIN items i ON i.id = r.item_id
         WHERE r.status = 'scheduled' AND r.due_at <= ?1
           AND (r.next_attempt_at IS NULL OR r.next_attempt_at <= ?1)
           AND i.status = 'active'
         ORDER BY r.due_at ASC
         LIMIT 50",
    )?;
    let rows = stmt
        .query_map([now], |r| {
            Ok(DueReminder {
                reminder_id: r.get(0)?,
                item_id: r.get(1)?,
                user_id: r.get(2)?,
                attempts: r.get(3)?,
                due_at: r.get(4)?,
                title: r.get(5)?,
                description: r.get(6)?,
                url: r.get(7)?,
                notes: r.get(8)?,
                priority: r.get(9)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Delivery {
    /// Email sent successfully.
    Sent,
    /// No (enabled) SMTP config: desktop notification only.
    NotifiedOnly,
    /// Email failed; retried later unless attempts are exhausted.
    Failed(String),
}

/// Records a delivery outcome. Returns true if the reminder left the
/// `scheduled` state (i.e. the user should now be prompted to act).
///
/// If the user already acted on the reminder while the email was being sent
/// (it is no longer `scheduled`), nothing is recorded and false is returned.
pub fn record_delivery(conn: &mut Connection, due: &DueReminder, outcome: &Delivery, now: i64) -> Result<bool> {
    let tx = conn.transaction()?;
    let attempts = due.attempts + 1;
    let exhausted = attempts >= MAX_ATTEMPTS;
    let (changed, event, detail, fired) = match outcome {
        Delivery::Sent => (
            tx.execute(
                "UPDATE reminders SET status = 'sent', attempts = ?1, delivered_at = ?2, last_error = NULL
                 WHERE id = ?3 AND status = 'scheduled'",
                params![attempts, now, due.reminder_id],
            )?,
            "email_sent",
            String::new(),
            true,
        ),
        Delivery::NotifiedOnly => (
            tx.execute(
                "UPDATE reminders SET status = 'notified', delivered_at = ?1, last_error = 'Email not configured'
                 WHERE id = ?2 AND status = 'scheduled'",
                params![now, due.reminder_id],
            )?,
            "notified",
            "Email not configured".to_owned(),
            true,
        ),
        Delivery::Failed(err) if exhausted => (
            tx.execute(
                "UPDATE reminders SET status = 'failed', attempts = ?1, delivered_at = ?2, last_error = ?3
                 WHERE id = ?4 AND status = 'scheduled'",
                params![attempts, now, err, due.reminder_id],
            )?,
            "email_failed",
            err.clone(),
            true,
        ),
        Delivery::Failed(err) => (
            tx.execute(
                "UPDATE reminders SET attempts = ?1, last_error = ?2, next_attempt_at = ?3
                 WHERE id = ?4 AND status = 'scheduled'",
                params![attempts, err, now + RETRY_BACKOFF_SECS * attempts, due.reminder_id],
            )?,
            "email_retry",
            format!("Attempt {attempts} failed: {err}"),
            false,
        ),
    };
    if changed == 0 {
        return Ok(false);
    }
    add_history(&tx, due.item_id, Some(due.reminder_id), event, &detail, now)?;
    tx.commit()?;
    Ok(fired)
}

// ---------------------------------------------------------------- smtp

pub fn get_smtp(conn: &Connection, user_id: &str) -> Result<Option<(SmtpConfig, i64)>> {
    Ok(conn
        .query_row(
            "SELECT host, port, security, username, from_address, from_name, recipient, enabled, updated_at
             FROM smtp_configs WHERE user_id = ?1",
            [user_id],
            |r| {
                Ok((
                    SmtpConfig {
                        host: r.get(0)?,
                        port: r.get(1)?,
                        security: r.get(2)?,
                        username: r.get(3)?,
                        from_address: r.get(4)?,
                        from_name: r.get(5)?,
                        recipient: r.get(6)?,
                        enabled: r.get(7)?,
                    },
                    r.get(8)?,
                ))
            },
        )
        .optional()?)
}

pub fn save_smtp(conn: &Connection, user_id: &str, cfg: &SmtpConfig, now: i64) -> Result<()> {
    conn.execute(
        "INSERT INTO smtp_configs
             (user_id, host, port, security, username, from_address, from_name, recipient, enabled, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
         ON CONFLICT(user_id) DO UPDATE SET
             host = excluded.host, port = excluded.port, security = excluded.security,
             username = excluded.username, from_address = excluded.from_address,
             from_name = excluded.from_name, recipient = excluded.recipient,
             enabled = excluded.enabled, updated_at = excluded.updated_at",
        params![
            user_id, cfg.host, cfg.port, cfg.security, cfg.username,
            cfg.from_address, cfg.from_name, cfg.recipient, cfg.enabled, now
        ],
    )?;
    Ok(())
}

pub fn delete_smtp(conn: &Connection, user_id: &str) -> Result<()> {
    conn.execute("DELETE FROM smtp_configs WHERE user_id = ?1", [user_id])?;
    Ok(())
}

// ---------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_in_memory;

    const NOW: i64 = 1_800_000_000;

    fn setup() -> Connection {
        let conn = open_in_memory();
        ensure_user(&conn, "u1", NOW).unwrap();
        conn
    }

    fn input(title: &str) -> ItemInput {
        ItemInput {
            title: title.into(),
            description: String::new(),
            url: String::new(),
            notes: String::new(),
            priority: "medium".into(),
        }
    }

    #[test]
    fn full_reminder_cycle() {
        let mut conn = setup();
        let u = "u1";
        let id = create_item(&mut conn, u, &input("Review PR"), Some(NOW + 3600), NOW).unwrap();
        assert_eq!(get_item(&conn, u, id, NOW).unwrap().state, ItemState::Upcoming);

        // Once the due time passes it is overdue, even before the scheduler runs.
        assert_eq!(get_item(&conn, u, id, NOW + 3601).unwrap().state, ItemState::Overdue);

        let due = due_reminders(&conn, NOW + 3601).unwrap();
        assert_eq!(due.len(), 1);
        assert!(record_delivery(&mut conn, &due[0], &Delivery::Sent, NOW + 3601).unwrap());
        assert!(due_reminders(&conn, NOW + 9999).unwrap().is_empty());
        assert_eq!(get_item(&conn, u, id, NOW + 3601).unwrap().state, ItemState::Overdue);

        // Remind again later → upcoming with a fresh reminder.
        schedule_reminder(&mut conn, u, id, NOW + 7200, NOW + 3700).unwrap();
        let item = get_item(&conn, u, id, NOW + 3700).unwrap();
        assert_eq!(item.state, ItemState::Upcoming);
        assert_eq!(item.reminder.unwrap().due_at, NOW + 7200);

        mark_pending(&mut conn, u, id, NOW + 3800).unwrap();
        assert_eq!(get_item(&conn, u, id, NOW + 3800).unwrap().state, ItemState::Pending);

        set_item_status(&mut conn, u, id, "completed", NOW + 3900).unwrap();
        let item = get_item(&conn, u, id, NOW + 3900).unwrap();
        assert_eq!(item.state, ItemState::Completed);
        assert!(item.reminder.is_none());

        let events: Vec<_> = history(&conn, u, id).unwrap().into_iter().map(|h| h.event).collect();
        assert_eq!(
            events,
            ["completed", "marked_pending", "rescheduled", "email_sent", "scheduled", "created"]
        );
    }

    #[test]
    fn retries_then_fails() {
        let mut conn = setup();
        let u = "u1";
        let id = create_item(&mut conn, u, &input("x"), Some(NOW), NOW).unwrap();
        let mut t = NOW;
        for attempt in 1..=MAX_ATTEMPTS {
            let due = due_reminders(&conn, t).unwrap();
            assert_eq!(due.len(), 1, "attempt {attempt}");
            let fired = record_delivery(&mut conn, &due[0], &Delivery::Failed("boom".into()), t).unwrap();
            assert_eq!(fired, attempt == MAX_ATTEMPTS);
            assert!(due_reminders(&conn, t).unwrap().is_empty(), "backoff applies");
            t += RETRY_BACKOFF_SECS * attempt;
        }
        let item = get_item(&conn, u, id, t).unwrap();
        assert_eq!(item.reminder.unwrap().status, "failed");
        assert_eq!(item.state, ItemState::Overdue);
    }

    #[test]
    fn users_are_isolated_and_input_validated() {
        let mut conn = setup();
        let id = create_item(&mut conn, "u1", &input("mine"), None, NOW).unwrap();
        ensure_user(&conn, "u2", NOW).unwrap();
        assert!(matches!(get_item(&conn, "u2", id, NOW), Err(AppError::NotFound)));
        assert!(matches!(delete_item(&conn, "u2", id), Err(AppError::NotFound)));

        let mut bad = input("ok");
        bad.url = "javascript:alert(1)".into();
        assert!(matches!(create_item(&mut conn, "u1", &bad, None, NOW), Err(AppError::Validation(_))));
        assert!(matches!(
            create_item(&mut conn, "u1", &input("   "), None, NOW),
            Err(AppError::Validation(_))
        ));
    }
}

#[cfg(test)]
mod lifecycle_tests {
    use super::*;
    use crate::db::open_in_memory;

    const NOW: i64 = 1_800_000_000;
    const U: &str = "u1";

    fn setup() -> Connection {
        let conn = open_in_memory();
        ensure_user(&conn, U, NOW).unwrap();
        conn
    }

    fn input(title: &str) -> ItemInput {
        ItemInput {
            title: title.into(),
            description: " desc ".into(),
            url: String::new(),
            notes: String::new(),
            priority: "medium".into(),
        }
    }

    fn count(conn: &Connection, sql: &str) -> i64 {
        conn.query_row(sql, [], |r| r.get(0)).unwrap()
    }

    fn open_reminders(conn: &Connection, item: i64) -> i64 {
        conn.query_row(
            &format!("SELECT COUNT(*) FROM reminders WHERE item_id = ?1 AND status IN {OPEN_STATUSES}"),
            [item],
            |r| r.get(0),
        )
        .unwrap()
    }

    fn events(conn: &Connection, item: i64) -> Vec<String> {
        history(conn, U, item).unwrap().into_iter().map(|h| h.event).collect()
    }

    #[test]
    fn ensure_user_is_idempotent() {
        let conn = setup();
        ensure_user(&conn, U, NOW + 5).unwrap();
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM users"), 1);
    }

    #[test]
    fn create_without_reminder_is_pending_and_trimmed() {
        let mut conn = setup();
        let id = create_item(&mut conn, U, &input("  Title  "), None, NOW).unwrap();
        let item = get_item(&conn, U, id, NOW).unwrap();
        assert_eq!(item.state, ItemState::Pending);
        assert_eq!(item.title, "Title");
        assert_eq!(item.description, "desc");
        assert!(item.reminder.is_none());
        assert_eq!(events(&conn, id), ["created"]);
    }

    #[test]
    fn title_limits_count_characters_not_bytes() {
        let mut conn = setup();
        create_item(&mut conn, U, &input(&"é".repeat(200)), None, NOW).unwrap();
        assert!(matches!(
            create_item(&mut conn, U, &input(&"é".repeat(201)), None, NOW),
            Err(AppError::Validation(_))
        ));
    }

    #[test]
    fn priority_and_url_validation() {
        let mut conn = setup();
        for p in ["low", "medium", "high", "urgent"] {
            let mut i = input("x");
            i.priority = p.into();
            create_item(&mut conn, U, &i, None, NOW).unwrap();
        }
        let mut i = input("x");
        i.priority = "critical".into();
        assert!(create_item(&mut conn, U, &i, None, NOW).is_err());

        for (url, ok) in [
            ("https://example.com/a?b=1", true),
            ("http://localhost:3000", true),
            ("  https://trim.me  ", true),
            ("ftp://example.com", false),
            ("file:///etc/passwd", false),
            ("not a url", false),
        ] {
            let mut i = input("x");
            i.url = url.into();
            assert_eq!(create_item(&mut conn, U, &i, None, NOW).is_ok(), ok, "{url}");
        }
    }

    #[test]
    fn update_item_and_ownership() {
        let mut conn = setup();
        let id = create_item(&mut conn, U, &input("old"), Some(NOW + 100), NOW).unwrap();
        let mut i = input("new");
        i.priority = "urgent".into();
        i.notes = "n".into();
        update_item(&conn, U, id, &i, NOW + 1).unwrap();
        let item = get_item(&conn, U, id, NOW + 1).unwrap();
        assert_eq!((item.title.as_str(), item.priority.as_str(), item.notes.as_str()), ("new", "urgent", "n"));
        assert_eq!(item.updated_at, NOW + 1);
        assert_eq!(item.reminder.unwrap().due_at, NOW + 100, "editing keeps the reminder");

        assert!(matches!(update_item(&conn, "other", id, &i, NOW), Err(AppError::NotFound)));
        assert!(matches!(update_item(&conn, U, 9999, &i, NOW), Err(AppError::NotFound)));
        assert!(matches!(update_item(&conn, U, id, &input(""), NOW), Err(AppError::Validation(_))));
    }

    #[test]
    fn delete_cascades_reminders_and_history() {
        let mut conn = setup();
        let id = create_item(&mut conn, U, &input("x"), Some(NOW + 100), NOW).unwrap();
        schedule_reminder(&mut conn, U, id, NOW + 200, NOW).unwrap();
        delete_item(&conn, U, id).unwrap();
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM reminders"), 0);
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM reminder_history"), 0);
        assert!(matches!(delete_item(&conn, U, id), Err(AppError::NotFound)));
    }

    #[test]
    fn only_one_open_reminder_per_item() {
        let mut conn = setup();
        let id = create_item(&mut conn, U, &input("x"), Some(NOW + 100), NOW).unwrap();
        for k in 1..=5 {
            schedule_reminder(&mut conn, U, id, NOW + 100 * k, NOW).unwrap();
            assert_eq!(open_reminders(&conn, id), 1);
        }
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM reminders WHERE status = 'cancelled'"), 5);
        assert_eq!(list_items(&conn, U, NOW).unwrap().len(), 1, "no duplicate rows from the join");
    }

    #[test]
    fn archiving_and_completing_close_reminders() {
        let mut conn = setup();
        // Future (never fired) reminder → cancelled.
        let a = create_item(&mut conn, U, &input("a"), Some(NOW + 100), NOW).unwrap();
        set_item_status(&mut conn, U, a, "archived", NOW).unwrap();
        assert_eq!(count(&conn, &format!("SELECT COUNT(*) FROM reminders WHERE item_id={a} AND status='cancelled'")), 1);
        assert_eq!(get_item(&conn, U, a, NOW).unwrap().state, ItemState::Archived);

        // Fired reminder → resolved.
        let b = create_item(&mut conn, U, &input("b"), Some(NOW), NOW).unwrap();
        let due = due_reminders(&conn, NOW).unwrap();
        record_delivery(&mut conn, &due[0], &Delivery::Sent, NOW).unwrap();
        set_item_status(&mut conn, U, b, "completed", NOW + 5).unwrap();
        assert_eq!(count(&conn, &format!("SELECT COUNT(*) FROM reminders WHERE item_id={b} AND status='resolved'")), 1);
        let item = get_item(&conn, U, b, NOW + 5).unwrap();
        assert_eq!(item.completed_at, Some(NOW + 5));

        // Reopen → pending, completed_at cleared.
        set_item_status(&mut conn, U, b, "active", NOW + 6).unwrap();
        let item = get_item(&conn, U, b, NOW + 6).unwrap();
        assert_eq!(item.state, ItemState::Pending);
        assert_eq!(item.completed_at, None);
        assert_eq!(events(&conn, b)[0], "reopened");
    }

    #[test]
    fn set_status_validation_and_noop() {
        let mut conn = setup();
        let id = create_item(&mut conn, U, &input("x"), None, NOW).unwrap();
        assert!(matches!(set_item_status(&mut conn, U, id, "deleted", NOW), Err(AppError::Validation(_))));
        set_item_status(&mut conn, U, id, "active", NOW).unwrap();
        assert_eq!(events(&conn, id), ["created"], "same status records nothing");
        assert!(matches!(set_item_status(&mut conn, "other", id, "completed", NOW), Err(AppError::NotFound)));
    }

    #[test]
    fn scheduling_or_pending_reopens_completed_items() {
        let mut conn = setup();
        let id = create_item(&mut conn, U, &input("x"), None, NOW).unwrap();
        set_item_status(&mut conn, U, id, "completed", NOW).unwrap();
        schedule_reminder(&mut conn, U, id, NOW + 100, NOW + 1).unwrap();
        let item = get_item(&conn, U, id, NOW + 1).unwrap();
        assert_eq!((item.status.as_str(), item.state), ("active", ItemState::Upcoming));
        assert_eq!(item.completed_at, None);

        set_item_status(&mut conn, U, id, "archived", NOW + 2).unwrap();
        mark_pending(&mut conn, U, id, NOW + 3).unwrap();
        assert_eq!(get_item(&conn, U, id, NOW + 3).unwrap().state, ItemState::Pending);
    }

    #[test]
    fn due_reminder_selection() {
        let mut conn = setup();
        let due_now = create_item(&mut conn, U, &input("due"), Some(NOW), NOW).unwrap();
        create_item(&mut conn, U, &input("future"), Some(NOW + 1), NOW).unwrap();
        let archived = create_item(&mut conn, U, &input("archived"), Some(NOW), NOW).unwrap();
        set_item_status(&mut conn, U, archived, "archived", NOW).unwrap();

        let due = due_reminders(&conn, NOW).unwrap();
        assert_eq!(due.iter().map(|d| d.item_id).collect::<Vec<_>>(), [due_now]);
        assert_eq!(due[0].user_id, U);
        assert_eq!(due[0].title, "due");
    }

    #[test]
    fn delivery_after_user_acted_is_ignored() {
        // The scheduler picked the reminder, then the user marked the item done
        // while the email was in flight.
        let mut conn = setup();
        let id = create_item(&mut conn, U, &input("x"), Some(NOW), NOW).unwrap();
        let due = due_reminders(&conn, NOW).unwrap();
        set_item_status(&mut conn, U, id, "completed", NOW + 1).unwrap();
        let before = events(&conn, id);
        assert!(!record_delivery(&mut conn, &due[0], &Delivery::Sent, NOW + 2).unwrap());
        assert_eq!(events(&conn, id), before, "no history for a reminder the user already handled");

        // Same for a reschedule during delivery: the new reminder must stay scheduled.
        let id = create_item(&mut conn, U, &input("y"), Some(NOW), NOW).unwrap();
        let due = due_reminders(&conn, NOW).unwrap();
        schedule_reminder(&mut conn, U, id, NOW + 500, NOW + 1).unwrap();
        assert!(!record_delivery(&mut conn, &due[0], &Delivery::Failed("x".into()), NOW + 2).unwrap());
        let r = get_item(&conn, U, id, NOW + 2).unwrap().reminder.unwrap();
        assert_eq!((r.status.as_str(), r.due_at, r.attempts), ("scheduled", NOW + 500, 0));
    }

    #[test]
    fn list_is_scoped_and_ordered_by_due_time() {
        let mut conn = setup();
        ensure_user(&conn, "u2", NOW).unwrap();
        let late = create_item(&mut conn, U, &input("late"), Some(NOW + 300), NOW).unwrap();
        let soon = create_item(&mut conn, U, &input("soon"), Some(NOW + 100), NOW).unwrap();
        create_item(&mut conn, "u2", &input("theirs"), Some(NOW + 50), NOW).unwrap();
        let ids: Vec<_> = list_items(&conn, U, NOW).unwrap().into_iter().map(|i| i.id).collect();
        assert_eq!(ids, [soon, late]);
        assert!(matches!(history(&conn, "u2", soon), Err(AppError::NotFound)));
    }

    #[test]
    fn smtp_settings_roundtrip() {
        let conn = setup();
        assert!(get_smtp(&conn, U).unwrap().is_none());
        let mut cfg = SmtpConfig {
            host: "smtp.example.com".into(),
            port: 587,
            security: "starttls".into(),
            username: "me".into(),
            from_address: "me@example.com".into(),
            from_name: "Me".into(),
            recipient: "me@example.com".into(),
            enabled: true,
        };
        save_smtp(&conn, U, &cfg, NOW).unwrap();
        cfg.port = 465;
        cfg.security = "tls".into();
        cfg.enabled = false;
        save_smtp(&conn, U, &cfg, NOW + 1).unwrap();
        let (got, updated) = get_smtp(&conn, U).unwrap().unwrap();
        assert_eq!((got.port, got.security.as_str(), got.enabled, updated), (465, "tls", false, NOW + 1));
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM smtp_configs"), 1);
        delete_smtp(&conn, U).unwrap();
        assert!(get_smtp(&conn, U).unwrap().is_none());
    }

    #[test]
    fn migrations_are_idempotent_on_reopen() {
        let dir = std::env::temp_dir().join(format!("reminder-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.db");
        {
            let mut conn = crate::db::open(&path).unwrap();
            ensure_user(&conn, U, NOW).unwrap();
            create_item(&mut conn, U, &input("persisted"), None, NOW).unwrap();
        }
        let conn = crate::db::open(&path).unwrap();
        assert_eq!(list_items(&conn, U, NOW).unwrap()[0].title, "persisted");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
