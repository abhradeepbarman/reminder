use std::time::Duration;

use chrono::{Local, TimeZone};
use lettre::message::{Mailbox, MultiPart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};

use crate::error::{AppError, Result};
use crate::models::{DueReminder, SmtpConfig};

pub fn validate(cfg: &SmtpConfig) -> Result<()> {
    if cfg.host.trim().is_empty() {
        return Err(AppError::Validation("SMTP host is required.".into()));
    }
    if cfg.port == 0 {
        return Err(AppError::Validation("SMTP port is required.".into()));
    }
    if !matches!(cfg.security.as_str(), "starttls" | "tls" | "none") {
        return Err(AppError::Validation("Invalid security mode.".into()));
    }
    from_mailbox(cfg)?;
    cfg.recipient
        .trim()
        .parse::<Mailbox>()
        .map_err(|_| AppError::Validation("Recipient is not a valid email address.".into()))?;
    Ok(())
}

fn from_mailbox(cfg: &SmtpConfig) -> Result<Mailbox> {
    let address = cfg
        .from_address
        .trim()
        .parse()
        .map_err(|_| AppError::Validation("From address is not a valid email address.".into()))?;
    let name = cfg.from_name.trim();
    Ok(Mailbox::new((!name.is_empty()).then(|| name.to_owned()), address))
}

fn transport(cfg: &SmtpConfig, password: Option<&str>) -> Result<AsyncSmtpTransport<Tokio1Executor>> {
    let host = cfg.host.trim();
    let builder = match cfg.security.as_str() {
        "tls" => AsyncSmtpTransport::<Tokio1Executor>::relay(host),
        "starttls" => AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(host),
        _ => Ok(AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(host)),
    }
    .map_err(|e| AppError::Email(e.to_string()))?;

    let mut builder = builder.port(cfg.port).timeout(Some(Duration::from_secs(30)));
    if !cfg.username.trim().is_empty() {
        builder = builder.credentials(Credentials::new(
            cfg.username.trim().to_owned(),
            password.unwrap_or_default().to_owned(),
        ));
    }
    Ok(builder.build())
}

async fn send(cfg: &SmtpConfig, password: Option<&str>, subject: &str, text: String, html: String) -> Result<()> {
    let to: Mailbox = cfg
        .recipient
        .trim()
        .parse()
        .map_err(|_| AppError::Validation("Recipient is not a valid email address.".into()))?;
    let message = Message::builder()
        .from(from_mailbox(cfg)?)
        .to(to)
        .subject(subject)
        .multipart(MultiPart::alternative_plain_html(text, html))
        .map_err(|e| AppError::Email(e.to_string()))?;
    transport(cfg, password)?
        .send(message)
        .await
        .map_err(|e| AppError::Email(e.to_string()))?;
    Ok(())
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn format_date(ts: i64) -> String {
    Local
        .timestamp_opt(ts, 0)
        .single()
        .map(|t| t.format("%a %d %b %Y").to_string())
        .unwrap_or_default()
}

const PRIORITY_RANK: [&str; 4] = ["urgent", "high", "medium", "low"];

fn rank(priority: &str) -> usize {
    PRIORITY_RANK.iter().position(|p| *p == priority).unwrap_or(PRIORITY_RANK.len())
}

pub fn digest_subject(items: &[DueReminder]) -> String {
    match items {
        [one] => format!("Reminder: {}", one.title),
        many => format!("Reminders: {} items due", many.len()),
    }
}

/// Sends one email covering every given reminder (all due for the same user),
/// most urgent first.
pub async fn send_digest(cfg: &SmtpConfig, password: Option<&str>, items: &[DueReminder]) -> Result<()> {
    if items.is_empty() {
        return Ok(());
    }
    let mut sorted: Vec<&DueReminder> = items.iter().collect();
    sorted.sort_by_key(|r| (rank(&r.priority), r.due_at));

    let subject = digest_subject(items);
    let heading = match items.len() {
        1 => "You asked to be reminded about this".to_owned(),
        n => format!("You have {n} reminders"),
    };

    let mut text = format!("{heading}:\n");
    let mut cards = String::new();
    for r in sorted {
        let due = format_date(r.due_at);
        text.push_str(&format!("\n• {} [{}] (due {})\n", r.title, r.priority, due));

        let mut body = String::new();
        for (label, value) in [("Description", &r.description), ("Notes", &r.notes)] {
            if !value.is_empty() {
                text.push_str(&format!("  {label}: {}\n", value.replace('\n', "\n    ")));
                body.push_str(&format!(
                    "<h4 style=\"margin:12px 0 2px;font-size:12px;color:#a3a3a3\">{label}</h4>\
                     <p style=\"margin:0;white-space:pre-wrap\">{}</p>",
                    escape(value)
                ));
            }
        }
        if !r.url.is_empty() {
            text.push_str(&format!("  Reference: {}\n", r.url));
            body.push_str(&format!(
                "<p style=\"margin:12px 0 0\"><a href=\"{0}\" style=\"color:#facc15\">{0}</a></p>",
                escape(&r.url)
            ));
        }
        cards.push_str(&format!(
            "<div style=\"margin-top:16px;padding:16px;background:#202020;border:1px solid #2b2b2b;\
             border-left:3px solid #facc15;border-radius:10px\">\
             <h3 style=\"margin:0;font-size:16px\">{}</h3>\
             <p style=\"margin:4px 0 0;font-size:13px;color:#a3a3a3\">Priority: <b style=\"color:#ededed\">{}</b> · Due {}</p>\
             {body}</div>",
            escape(&r.title),
            escape(&r.priority),
            escape(&due)
        ));
    }
    let footer = "Open the Reminder app to mark items completed, pending, or schedule the next reminder.";
    text.push_str(&format!("\n—\n{footer}\n"));

    let html = format!(
        "<div style=\"font-family:system-ui,sans-serif;background:#121212;padding:24px\">\
         <div style=\"max-width:560px;margin:auto;background:#1a1a1a;border:1px solid #2b2b2b;\
         border-radius:12px;padding:24px;color:#ededed\">\
         <h2 style=\"margin:0;font-size:20px\">{}</h2>{cards}\
         <p style=\"margin:24px 0 0;font-size:12px;color:#6f6f6f\">{footer}</p></div></div>",
        escape(&heading)
    );

    send(cfg, password, &subject, text, html).await
}

pub async fn send_test(cfg: &SmtpConfig, password: Option<&str>) -> Result<()> {
    validate(cfg)?;
    send(
        cfg,
        password,
        "Reminder: test email",
        "Your SMTP settings work. Reminder emails will be delivered to this address.".into(),
        "<p style=\"font-family:system-ui,sans-serif\">Your SMTP settings work. \
         Reminder emails will be delivered to this address.</p>"
            .into(),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{FakeSmtp, Mode};

    fn plain_cfg(port: u16) -> SmtpConfig {
        SmtpConfig {
            host: "127.0.0.1".into(),
            port,
            security: "none".into(),
            username: String::new(),
            from_address: "bot@example.com".into(),
            from_name: "Reminder Bot".into(),
            recipient: "me@example.com".into(),
            enabled: true,
        }
    }

    pub fn reminder() -> DueReminder {
        DueReminder {
            reminder_id: 1,
            item_id: 1,
            user_id: "u".into(),
            attempts: 0,
            due_at: 1_800_000_000,
            title: "Fix <flaky> test".into(),
            description: "It fails on CI".into(),
            url: "https://example.com/issue/1".into(),
            notes: "check \"retry\" & logs".into(),
            priority: "high".into(),
        }
    }

    #[tokio::test]
    async fn sends_reminder_email_with_all_fields() {
        let server = FakeSmtp::start(Mode::Accept, 1);
        send_digest(&plain_cfg(server.port), None, &[reminder()]).await.unwrap();
        let t = decode_qp(&server.finish());
        assert!(t.contains("MAIL FROM:<bot@example.com>"));
        assert!(t.contains("RCPT TO:<me@example.com>"));
        assert!(t.contains("Subject: Reminder: Fix <flaky> test"));
        assert!(t.contains("From: \"Reminder Bot\" <bot@example.com>"));
        assert!(t.contains("Fix &lt;flaky&gt; test"), "HTML body must be escaped");
        assert!(t.contains("check &quot;retry&quot; &amp; logs"), "notes escaped in HTML");
        assert!(t.contains("It fails on CI"));
        assert!(t.contains("https://example.com/issue/1"));
        assert!(t.contains("[high]"));
        assert!(t.contains("Priority: <b style=\"color:#ededed\">high</b>"));
        assert!(!t.contains("AUTH"), "no credentials without a username");
    }

    #[tokio::test]
    async fn omits_empty_sections() {
        let server = FakeSmtp::start(Mode::Accept, 1);
        let mut r = reminder();
        r.description.clear();
        r.notes.clear();
        r.url.clear();
        send_digest(&plain_cfg(server.port), None, &[r]).await.unwrap();
        let t = server.finish();
        assert!(!t.contains("Description"));
        assert!(!t.contains("Notes"));
        assert!(!t.contains("Reference:"));
    }

    #[tokio::test]
    async fn digest_combines_items_in_one_email_most_urgent_first() {
        let server = FakeSmtp::start(Mode::Accept, 1);
        let mk = |title: &str, priority: &str| DueReminder {
            title: title.into(),
            priority: priority.into(),
            ..reminder()
        };
        let items = [mk("low thing", "low"), mk("urgent thing", "urgent"), mk("medium thing", "medium")];
        send_digest(&plain_cfg(server.port), None, &items).await.unwrap();
        let t = decode_qp(&server.finish());
        assert_eq!(t.matches("DATA\r\n").count(), 1, "exactly one email");
        assert!(t.contains("Subject: Reminders: 3 items due"));
        assert!(t.contains("You have 3 reminders"));
        let pos = |s: &str| t.find(&format!(">{s}</h3>")).unwrap_or_else(|| panic!("{s} missing"));
        assert!(pos("urgent thing") < pos("medium thing"));
        assert!(pos("medium thing") < pos("low thing"));
    }

    #[tokio::test]
    async fn empty_digest_sends_nothing() {
        // No server listening: would error if it tried to connect.
        send_digest(&plain_cfg(1), None, &[]).await.unwrap();
    }

    #[test]
    fn subject_lines() {
        assert_eq!(digest_subject(&[reminder()]), "Reminder: Fix <flaky> test");
        assert_eq!(digest_subject(&[reminder(), reminder()]), "Reminders: 2 items due");
    }

    #[tokio::test]
    async fn authenticates_when_username_set() {
        let server = FakeSmtp::start(Mode::AcceptWithAuth, 1);
        let mut cfg = plain_cfg(server.port);
        cfg.username = "user@example.com".into();
        send_test(&cfg, Some("pw")).await.unwrap();
        let t = server.finish();
        assert!(t.contains("AUTH PLAIN"), "transcript: {t}");
        assert!(t.contains("Subject: Reminder: test email"));
    }

    #[tokio::test]
    async fn surfaces_server_rejection() {
        let server = FakeSmtp::start(Mode::RejectRecipient, 1);
        let err = send_test(&plain_cfg(server.port), None).await.unwrap_err();
        assert!(matches!(err, AppError::Email(_)), "{err}");
        assert!(err.to_string().contains("no such user"), "{err}");
        drop(server);
    }

    #[tokio::test]
    async fn starttls_never_falls_back_to_plaintext() {
        // The fake server does not offer STARTTLS; the client must refuse to send.
        let server = FakeSmtp::start(Mode::Accept, 1);
        let mut cfg = plain_cfg(server.port);
        cfg.security = "starttls".into();
        assert!(send_test(&cfg, None).await.is_err());
        let t = server.finish();
        assert!(!t.contains("MAIL FROM"), "message must not be sent unencrypted: {t}");
    }

    #[tokio::test]
    async fn unreachable_server_errors() {
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        // Listener dropped → connection refused.
        assert!(send_test(&plain_cfg(port), None).await.is_err());
    }

    #[test]
    fn validates_config() {
        let mut cfg = plain_cfg(587);
        assert!(validate(&cfg).is_ok());

        cfg.host = "  ".into();
        assert!(validate(&cfg).is_err());
        cfg.host = "smtp.example.com".into();

        cfg.port = 0;
        assert!(validate(&cfg).is_err());
        cfg.port = 587;

        cfg.security = "ssl3".into();
        assert!(validate(&cfg).is_err());
        cfg.security = "tls".into();

        cfg.from_address = "not-an-email".into();
        assert!(validate(&cfg).is_err());
        cfg.from_address = " a@example.com ".into();
        assert!(validate(&cfg).is_ok(), "surrounding whitespace is trimmed");

        cfg.recipient = "nope".into();
        assert!(validate(&cfg).is_err());
    }

    /// Undoes quoted-printable soft line breaks so assertions can match body text.
    fn decode_qp(t: &str) -> String {
        t.replace("=\r\n", "").replace("=3D", "=")
    }

    #[test]
    fn escapes_html() {
        assert_eq!(escape(r#"<a href="x">'&'</a>"#), "&lt;a href=&quot;x&quot;&gt;&#39;&amp;&#39;&lt;/a&gt;");
    }

    /// Sends a real email using the SMTP settings saved in the app
    /// (`~/.local/share/com.reminder.app/reminder.db` + OS keychain).
    /// Opt-in: `cargo test live_smtp -- --ignored`.
    #[tokio::test]
    #[ignore]
    async fn live_smtp_from_saved_settings() {
        let path = dirs_data().join("com.reminder.app/reminder.db");
        let conn = rusqlite::Connection::open(path).unwrap();
        let (cfg, _) = crate::repo::get_smtp(&conn, crate::state::LOCAL_USER)
            .unwrap()
            .expect("no SMTP settings saved in the app");
        let password = crate::secrets::get(&crate::secrets::smtp_password_key(crate::state::LOCAL_USER)).unwrap();
        assert!(password.is_some(), "no SMTP password in the keychain");
        validate(&cfg).unwrap();

        let mut r = reminder();
        r.title = "Live test from Reminder's test suite".into();
        r.due_at = chrono::Utc::now().timestamp();
        let mut second = reminder();
        second.title = "Second item in the same digest".into();
        second.priority = "urgent".into();
        send_digest(&cfg, password.as_deref(), &[r, second]).await.unwrap();
    }

    fn dirs_data() -> std::path::PathBuf {
        std::env::var_os("XDG_DATA_HOME")
            .map(Into::into)
            .unwrap_or_else(|| std::path::PathBuf::from(std::env::var("HOME").unwrap()).join(".local/share"))
    }
}
