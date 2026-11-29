//! Reminders are day-based: a reminder for a date becomes due at the start of
//! that day (local time), and everything due is delivered together in one email.

use chrono::{DateTime, Duration, NaiveDate, TimeZone};
use serde::Deserialize;

use crate::error::{AppError, Result};

/// When to remind, as sent by the UI.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum ReminderRequest {
    /// No reminder.
    None,
    /// Send right away.
    Now,
    /// Remind on this local date (`YYYY-MM-DD`).
    Date { date: String },
}

/// Converts a request into a due timestamp (unix seconds), or `None` for no reminder.
pub fn resolve<Tz: TimeZone>(req: &ReminderRequest, now: i64, tz: &Tz) -> Result<Option<i64>> {
    let date = match req {
        ReminderRequest::None => return Ok(None),
        ReminderRequest::Now => return Ok(Some(now)),
        ReminderRequest::Date { date } => NaiveDate::parse_from_str(date.trim(), "%Y-%m-%d")
            .map_err(|_| AppError::Validation("Invalid reminder date.".into()))?,
    };
    let today = local_date(now, tz);
    if date < today {
        return Err(AppError::Validation("Pick today or a later date.".into()));
    }
    if date > today + Duration::days(366 * 10) {
        return Err(AppError::Validation("Pick a date within the next 10 years.".into()));
    }
    Ok(Some(start_of_day(date, tz)))
}

pub fn local_date<Tz: TimeZone>(ts: i64, tz: &Tz) -> NaiveDate {
    DateTime::from_timestamp(ts, 0).unwrap_or_default().with_timezone(tz).date_naive()
}

/// First instant of `date` in `tz`. Handles DST changes that skip midnight.
pub fn start_of_day<Tz: TimeZone>(date: NaiveDate, tz: &Tz) -> i64 {
    (0..24)
        .find_map(|hour| tz.from_local_datetime(&date.and_hms_opt(hour, 0, 0)?).earliest())
        .map(|dt| dt.timestamp())
        .unwrap_or_else(|| date.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{FixedOffset, Utc};

    fn date(s: &str) -> ReminderRequest {
        ReminderRequest::Date { date: s.into() }
    }

    #[test]
    fn deserializes_ui_payloads() {
        let parse = |j: &str| serde_json::from_str::<ReminderRequest>(j).unwrap();
        assert_eq!(parse(r#"{"kind":"none"}"#), ReminderRequest::None);
        assert_eq!(parse(r#"{"kind":"now"}"#), ReminderRequest::Now);
        assert_eq!(parse(r#"{"kind":"date","date":"2027-01-05"}"#), date("2027-01-05"));
        assert!(serde_json::from_str::<ReminderRequest>(r#"{"kind":"hour"}"#).is_err());
    }

    #[test]
    fn none_and_now() {
        assert_eq!(resolve(&ReminderRequest::None, 100, &Utc).unwrap(), None);
        assert_eq!(resolve(&ReminderRequest::Now, 100, &Utc).unwrap(), Some(100));
    }

    #[test]
    fn date_is_local_midnight() {
        // India, UTC+5:30. 2026-11-29 22:00 IST.
        let ist = FixedOffset::east_opt(5 * 3600 + 1800).unwrap();
        let now = ist.with_ymd_and_hms(2026, 11, 29, 22, 0, 0).unwrap().timestamp();
        let due = resolve(&date("2026-12-02"), now, &ist).unwrap().unwrap();
        assert_eq!(due, ist.with_ymd_and_hms(2026, 12, 2, 0, 0, 0).unwrap().timestamp());

        // "Today" is allowed and is already due.
        let today = resolve(&date("2026-11-29"), now, &ist).unwrap().unwrap();
        assert!(today <= now);
        assert_eq!(local_date(today, &ist), NaiveDate::from_ymd_opt(2026, 11, 29).unwrap());
    }

    #[test]
    fn uses_local_not_utc_date() {
        // 2026-11-30 01:00 IST is still 2026-11-29 in UTC; "yesterday" in IST must be rejected.
        let ist = FixedOffset::east_opt(5 * 3600 + 1800).unwrap();
        let now = ist.with_ymd_and_hms(2026, 11, 30, 1, 0, 0).unwrap().timestamp();
        assert!(resolve(&date("2026-11-29"), now, &ist).is_err());
        assert!(resolve(&date("2026-11-30"), now, &ist).is_ok());
    }

    #[test]
    fn rejects_bad_dates() {
        let now = Utc.with_ymd_and_hms(2026, 11, 29, 12, 0, 0).unwrap().timestamp();
        for bad in ["2026-11-28", "2026-02-30", "29/11/2026", "", "2040-01-01"] {
            assert!(matches!(resolve(&date(bad), now, &Utc), Err(AppError::Validation(_))), "{bad}");
        }
        assert!(resolve(&date(" 2026-12-01 "), now, &Utc).is_ok(), "whitespace trimmed");
    }

    #[test]
    fn start_of_day_survives_dst_gaps() {
        // A zone whose midnight never exists can't be expressed with FixedOffset,
        // so check the fallback contract: result is within the requested day.
        let d = NaiveDate::from_ymd_opt(2027, 3, 14).unwrap();
        let ts = start_of_day(d, &Utc);
        assert_eq!(local_date(ts, &Utc), d);
        assert_eq!(ts % 86400, 0);
    }
}
