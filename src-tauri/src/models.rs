use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemInput {
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub notes: String,
    pub priority: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReminderView {
    pub id: i64,
    pub due_at: i64,
    pub status: String,
    pub attempts: i64,
    pub last_error: Option<String>,
    pub delivered_at: Option<i64>,
}

/// Derived dashboard bucket for an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ItemState {
    Upcoming,
    Overdue,
    Pending,
    Completed,
    Archived,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemView {
    pub id: i64,
    pub title: String,
    pub description: String,
    pub url: String,
    pub notes: String,
    pub priority: String,
    pub status: String,
    pub state: ItemState,
    pub created_at: i64,
    pub updated_at: i64,
    pub completed_at: Option<i64>,
    pub reminder: Option<ReminderView>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub id: i64,
    pub reminder_id: Option<i64>,
    pub event: String,
    pub detail: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmtpConfig {
    pub host: String,
    pub port: u16,
    /// "starttls" | "tls" | "none"
    pub security: String,
    #[serde(default)]
    pub username: String,
    pub from_address: String,
    #[serde(default)]
    pub from_name: String,
    pub recipient: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SmtpView {
    #[serde(flatten)]
    pub config: SmtpConfig,
    pub has_password: bool,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmtpInput {
    #[serde(flatten)]
    pub config: SmtpConfig,
    /// `None` keeps the stored password; `Some("")` clears it.
    pub password: Option<String>,
}

/// Everything the scheduler needs to deliver one due reminder.
#[derive(Debug, Clone)]
pub struct DueReminder {
    pub reminder_id: i64,
    pub item_id: i64,
    pub user_id: String,
    pub attempts: i64,
    pub due_at: i64,
    pub title: String,
    pub description: String,
    pub url: String,
    pub notes: String,
    pub priority: String,
}
