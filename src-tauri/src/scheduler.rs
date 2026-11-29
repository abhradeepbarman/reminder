//! Background loop that delivers due reminders while the app (or its tray icon) is running.
//! Everything due for a user goes out together as one email and one notification.
//! Reminders that came due while the app was closed are delivered on the next start.

use std::collections::BTreeMap;
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::error::Result;
use crate::models::DueReminder;
use crate::repo::{self, Delivery};
use crate::state::{now, AppState};
use crate::{mailer, secrets};

const TICK: Duration = Duration::from_secs(15);
pub const CHANGED_EVENT: &str = "reminders-changed";

/// Looks up the SMTP password for a user id. Injected so tests avoid the OS keychain.
pub type PasswordLookup = fn(&str) -> Result<Option<String>>;

fn keychain_password(user_id: &str) -> Result<Option<String>> {
    secrets::get(&secrets::smtp_password_key(user_id))
}

pub fn start(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(TICK);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            let state = app.state::<AppState>();
            // Run on the regular tick, or immediately when "Send now" wakes us.
            tokio::select! {
                _ = interval.tick() => {}
                _ = state.wake.notified() => {}
            }
            if let Err(e) = tick(&app).await {
                eprintln!("[scheduler] {e}");
            }
        }
    });
}

async fn tick(app: &AppHandle) -> Result<()> {
    let state = app.state::<AppState>();
    let results = run_due(&state, now, keychain_password).await?;
    if results.is_empty() {
        return Ok(());
    }
    let fired: Vec<&DeliveryResult> = results.iter().filter(|r| r.fired).collect();
    if !fired.is_empty() {
        notify(app, &fired);
    }
    let _ = app.emit(CHANGED_EVENT, ());
    Ok(())
}

#[derive(Debug)]
pub struct DeliveryResult {
    pub reminder: DueReminder,
    pub outcome: Delivery,
    /// The reminder is now due for user action (notify the user).
    pub fired: bool,
}

/// Delivers every due reminder (one email per user) and records each outcome.
pub async fn run_due(state: &AppState, clock: fn() -> i64, password: PasswordLookup) -> Result<Vec<DeliveryResult>> {
    let due = repo::due_reminders(&state.db(), clock())?;
    let mut by_user: BTreeMap<String, Vec<DueReminder>> = BTreeMap::new();
    for r in due {
        by_user.entry(r.user_id.clone()).or_default().push(r);
    }

    let mut results = Vec::new();
    for (user_id, batch) in by_user {
        let outcome = deliver(state, &user_id, &batch, password).await;
        let mut db = state.db();
        for reminder in batch {
            let fired = repo::record_delivery(&mut db, &reminder, &outcome, clock())?;
            results.push(DeliveryResult { reminder, outcome: outcome.clone(), fired });
        }
    }
    Ok(results)
}

async fn deliver(state: &AppState, user_id: &str, batch: &[DueReminder], password: PasswordLookup) -> Delivery {
    let config = match repo::get_smtp(&state.db(), user_id) {
        Ok(Some((cfg, _))) if cfg.enabled => cfg,
        Ok(_) => return Delivery::NotifiedOnly,
        Err(e) => return Delivery::Failed(e.to_string()),
    };
    let password = match password(user_id) {
        Ok(p) => p,
        Err(e) => return Delivery::Failed(e.to_string()),
    };
    match mailer::send_digest(&config, password.as_deref(), batch).await {
        Ok(()) => Delivery::Sent,
        Err(e) => Delivery::Failed(e.to_string()),
    }
}

fn notify(app: &AppHandle, fired: &[&DeliveryResult]) {
    let title = match fired {
        [one] => format!("⏰ {}", one.reminder.title),
        many => format!("⏰ {} reminders due", many.len()),
    };
    let body = match &fired[0].outcome {
        Delivery::Sent => "Emailed to you. Open Reminder to mark done or snooze.".to_owned(),
        Delivery::NotifiedOnly => "Open Reminder to mark done or snooze.".to_owned(),
        Delivery::Failed(e) => format!("Email could not be sent: {e}"),
    };
    let _ = app.notification().builder().title(title).body(body).show();
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use crate::db::open_in_memory;
    use crate::error::AppError;
    use crate::models::{ItemInput, SmtpConfig};
    use crate::testutil::{FakeSmtp, Mode};

    const T0: i64 = 1_800_000_000;
    const USER: &str = "local";

    thread_local! {
        // tokio::test uses a current-thread runtime, so a thread-local clock is per test.
        static CLOCK: Cell<i64> = const { Cell::new(T0) };
    }
    fn clock() -> i64 {
        CLOCK.with(|c| c.get())
    }
    fn set_clock(t: i64) {
        CLOCK.with(|c| c.set(t));
    }
    fn no_password(_: &str) -> Result<Option<String>> {
        Ok(None)
    }
    fn locked_keychain(_: &str) -> Result<Option<String>> {
        Err(AppError::Secret("keychain locked".into()))
    }

    fn state() -> AppState {
        let conn = open_in_memory();
        repo::ensure_user(&conn, USER, T0).unwrap();
        AppState::new(conn)
    }

    fn add_item(state: &AppState, title: &str, due: Option<i64>) -> i64 {
        let input = ItemInput {
            title: title.into(),
            description: String::new(),
            url: String::new(),
            notes: String::new(),
            priority: "medium".into(),
        };
        repo::create_item(&mut state.db(), USER, &input, due, T0).unwrap()
    }

    fn set_smtp(state: &AppState, port: u16, enabled: bool) {
        let cfg = SmtpConfig {
            host: "127.0.0.1".into(),
            port,
            security: "none".into(),
            username: String::new(),
            from_address: "bot@example.com".into(),
            from_name: String::new(),
            recipient: "me@example.com".into(),
            enabled,
        };
        repo::save_smtp(&state.db(), USER, &cfg, T0).unwrap();
    }

    fn reminder_status(state: &AppState, item: i64) -> String {
        repo::get_item(&state.db(), USER, item, clock()).unwrap().reminder.unwrap().status
    }

    fn unused_port() -> u16 {
        std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
    }

    #[tokio::test]
    async fn nothing_due_does_nothing() {
        set_clock(T0);
        let s = state();
        add_item(&s, "future", Some(T0 + 3600));
        add_item(&s, "no reminder", None);
        assert!(run_due(&s, clock, no_password).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn without_smtp_reminder_fires_as_notification_only() {
        set_clock(T0 + 10);
        let s = state();
        let id = add_item(&s, "a", Some(T0));
        let res = run_due(&s, clock, no_password).await.unwrap();
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].outcome, Delivery::NotifiedOnly);
        assert!(res[0].fired);
        assert_eq!(reminder_status(&s, id), "notified");
        // Delivered exactly once.
        assert!(run_due(&s, clock, no_password).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn disabled_smtp_is_notification_only() {
        set_clock(T0 + 10);
        let s = state();
        set_smtp(&s, unused_port(), false);
        add_item(&s, "a", Some(T0));
        let res = run_due(&s, clock, no_password).await.unwrap();
        assert_eq!(res[0].outcome, Delivery::NotifiedOnly);
    }

    #[tokio::test]
    async fn reminders_due_together_go_in_one_email() {
        set_clock(T0 + 10);
        let s = state();
        let server = FakeSmtp::start(Mode::Accept, 1);
        set_smtp(&s, server.port, true);
        let a = add_item(&s, "first item", Some(T0));
        let b = add_item(&s, "second item", Some(T0 + 5));
        add_item(&s, "later", Some(T0 + 3600));

        let res = run_due(&s, clock, no_password).await.unwrap();
        assert_eq!(res.len(), 2);
        assert!(res.iter().all(|r| r.outcome == Delivery::Sent && r.fired));
        assert_eq!(reminder_status(&s, a), "sent");
        assert_eq!(reminder_status(&s, b), "sent");

        let t = server.finish();
        assert_eq!(t.matches("DATA\r\n").count(), 1, "one combined email");
        assert!(t.contains("Subject: Reminders: 2 items due"));
        assert!(t.contains("first item") && t.contains("second item"));
        assert!(!t.contains("later"));
    }

    #[tokio::test]
    async fn failed_email_retries_with_backoff_then_gives_up() {
        set_clock(T0);
        let s = state();
        set_smtp(&s, unused_port(), true);
        let id = add_item(&s, "a", Some(T0));

        let r1 = run_due(&s, clock, no_password).await.unwrap();
        assert!(matches!(r1[0].outcome, Delivery::Failed(_)));
        assert!(!r1[0].fired, "first failure is retried silently");
        assert_eq!(reminder_status(&s, id), "scheduled");

        // Within the 5-minute backoff nothing is retried.
        set_clock(T0 + 299);
        assert!(run_due(&s, clock, no_password).await.unwrap().is_empty());

        set_clock(T0 + 300);
        let r2 = run_due(&s, clock, no_password).await.unwrap();
        assert!(!r2[0].fired);

        set_clock(T0 + 300 + 600);
        let r3 = run_due(&s, clock, no_password).await.unwrap();
        assert!(r3[0].fired, "user is notified once retries are exhausted");
        assert_eq!(reminder_status(&s, id), "failed");

        let item = repo::get_item(&s.db(), USER, id, clock()).unwrap();
        assert_eq!(item.state, crate::models::ItemState::Overdue);
        assert_eq!(item.reminder.unwrap().attempts, 3);
    }

    #[tokio::test]
    async fn recovers_when_server_comes_back() {
        set_clock(T0);
        let s = state();
        set_smtp(&s, unused_port(), true);
        let id = add_item(&s, "a", Some(T0));
        run_due(&s, clock, no_password).await.unwrap();

        let server = FakeSmtp::start(Mode::Accept, 1);
        set_smtp(&s, server.port, true);
        set_clock(T0 + 300);
        let res = run_due(&s, clock, no_password).await.unwrap();
        assert_eq!(res[0].outcome, Delivery::Sent);
        let item = repo::get_item(&s.db(), USER, id, clock()).unwrap();
        let r = item.reminder.unwrap();
        assert_eq!(r.status, "sent");
        assert_eq!(r.last_error, None, "error cleared after success");
        server.finish();
    }

    #[tokio::test]
    async fn keychain_failure_is_a_delivery_failure() {
        set_clock(T0);
        let s = state();
        set_smtp(&s, unused_port(), true);
        add_item(&s, "a", Some(T0));
        let res = run_due(&s, clock, locked_keychain).await.unwrap();
        assert_eq!(res[0].outcome, Delivery::Failed("secure storage error: keychain locked".into()));
    }

    #[tokio::test]
    async fn each_reminder_is_emailed_only_once() {
        set_clock(T0 + 10);
        let s = state();
        let server = FakeSmtp::start(Mode::Accept, 2);
        set_smtp(&s, server.port, true);
        add_item(&s, "morning", Some(T0));
        assert_eq!(run_due(&s, clock, no_password).await.unwrap().len(), 1);

        // Later the same day: the already-sent one is not included again.
        set_clock(T0 + 4 * 3600);
        add_item(&s, "sent now", Some(T0 + 4 * 3600));
        let res = run_due(&s, clock, no_password).await.unwrap();
        assert_eq!(res.iter().map(|r| r.reminder.title.as_str()).collect::<Vec<_>>(), ["sent now"]);
        assert!(run_due(&s, clock, no_password).await.unwrap().is_empty());

        let t = server.finish();
        assert_eq!(t.matches("Subject: Reminder: morning").count(), 1, "{t}");
        assert_eq!(t.matches("Subject: Reminder: sent now").count(), 1, "{t}");
    }

    #[tokio::test]
    async fn digest_failure_applies_to_every_item_in_it() {
        set_clock(T0);
        let s = state();
        set_smtp(&s, unused_port(), true);
        let a = add_item(&s, "a", Some(T0));
        let b = add_item(&s, "b", Some(T0));
        let res = run_due(&s, clock, no_password).await.unwrap();
        assert_eq!(res.len(), 2);
        assert!(res.iter().all(|r| matches!(r.outcome, Delivery::Failed(_)) && !r.fired));
        for id in [a, b] {
            assert_eq!(repo::get_item(&s.db(), USER, id, clock()).unwrap().reminder.unwrap().attempts, 1);
        }
    }

    #[tokio::test]
    async fn completed_items_are_not_delivered() {
        set_clock(T0 + 10);
        let s = state();
        let id = add_item(&s, "a", Some(T0));
        repo::set_item_status(&mut s.db(), USER, id, "completed", T0).unwrap();
        assert!(run_due(&s, clock, no_password).await.unwrap().is_empty());
    }
}
