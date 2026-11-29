use tauri::State;

use crate::error::{AppError, Result};
use crate::models::*;
use crate::schedule::{self, ReminderRequest};
use crate::state::{now, AppState, LOCAL_USER as USER};
use crate::{mailer, repo, secrets};

/// Wakes the scheduler if the reminder is already due, so "Send now" is instant.
fn wake_if_due(state: &AppState, due_at: Option<i64>, now: i64) {
    if due_at.is_some_and(|d| d <= now) {
        state.wake.notify_one();
    }
}

// ---------------------------------------------------------------- items

#[tauri::command]
pub fn items_list(state: State<'_, AppState>) -> Result<Vec<ItemView>> {
    repo::list_items(&state.db(), USER, now())
}

#[tauri::command]
pub fn item_create(state: State<'_, AppState>, input: ItemInput, remind: ReminderRequest) -> Result<ItemView> {
    let now = now();
    let due_at = schedule::resolve(&remind, now, &chrono::Local)?;
    let item = {
        let mut db = state.db();
        let id = repo::create_item(&mut db, USER, &input, due_at, now)?;
        repo::get_item(&db, USER, id, now)?
    };
    wake_if_due(&state, due_at, now);
    Ok(item)
}

#[tauri::command]
pub fn item_update(state: State<'_, AppState>, id: i64, input: ItemInput) -> Result<ItemView> {
    let db = state.db();
    repo::update_item(&db, USER, id, &input, now())?;
    repo::get_item(&db, USER, id, now())
}

#[tauri::command]
pub fn item_delete(state: State<'_, AppState>, id: i64) -> Result<()> {
    repo::delete_item(&state.db(), USER, id)
}

#[tauri::command]
pub fn item_set_status(state: State<'_, AppState>, id: i64, status: String) -> Result<ItemView> {
    let mut db = state.db();
    repo::set_item_status(&mut db, USER, id, &status, now())?;
    repo::get_item(&db, USER, id, now())
}

#[tauri::command]
pub fn item_history(state: State<'_, AppState>, id: i64) -> Result<Vec<HistoryEntry>> {
    repo::history(&state.db(), USER, id)
}

#[tauri::command]
pub fn reminder_schedule(state: State<'_, AppState>, item_id: i64, remind: ReminderRequest) -> Result<ItemView> {
    let now = now();
    let due_at = schedule::resolve(&remind, now, &chrono::Local)?
        .ok_or_else(|| AppError::Validation("Choose when to be reminded.".into()))?;
    let item = {
        let mut db = state.db();
        repo::schedule_reminder(&mut db, USER, item_id, due_at, now)?;
        repo::get_item(&db, USER, item_id, now)?
    };
    wake_if_due(&state, Some(due_at), now);
    Ok(item)
}

#[tauri::command]
pub fn reminder_mark_pending(state: State<'_, AppState>, item_id: i64) -> Result<ItemView> {
    let mut db = state.db();
    repo::mark_pending(&mut db, USER, item_id, now())?;
    repo::get_item(&db, USER, item_id, now())
}

// ---------------------------------------------------------------- smtp

#[tauri::command]
pub fn smtp_get(state: State<'_, AppState>) -> Result<Option<SmtpView>> {
    let Some((config, updated_at)) = repo::get_smtp(&state.db(), USER)? else { return Ok(None) };
    let has_password = secrets::get(&secrets::smtp_password_key(USER))?.is_some();
    Ok(Some(SmtpView { config, has_password, updated_at }))
}

#[tauri::command]
pub fn smtp_save(state: State<'_, AppState>, input: SmtpInput) -> Result<SmtpView> {
    mailer::validate(&input.config)?;
    let key = secrets::smtp_password_key(USER);
    match input.password.as_deref() {
        Some("") => secrets::delete(&key)?,
        Some(pw) => secrets::set(&key, pw)?,
        None => {}
    }
    repo::save_smtp(&state.db(), USER, &input.config, now())?;
    let has_password = secrets::get(&key)?.is_some();
    Ok(SmtpView { config: input.config, has_password, updated_at: now() })
}

#[tauri::command]
pub fn smtp_delete(state: State<'_, AppState>) -> Result<()> {
    repo::delete_smtp(&state.db(), USER)?;
    secrets::delete(&secrets::smtp_password_key(USER))
}

/// Sends a test email with the given (possibly unsaved) settings. Falls back
/// to the stored password when none is provided.
#[tauri::command]
pub async fn smtp_test(input: SmtpInput) -> Result<()> {
    let password = match input.password {
        Some(pw) if !pw.is_empty() => Some(pw),
        _ => secrets::get(&secrets::smtp_password_key(USER))?,
    };
    mailer::send_test(&input.config, password.as_deref()).await
}
