use lettre::message::{header::ContentType, Mailbox, Message};
use lettre::transport::smtp::authentication::Credentials;
use lettre::transport::smtp::SmtpTransport;
use lettre::{Address, Transport};
use mf_config::{Config, SmtpConfig, SmtpTlsMode};
pub mod templates;

use std::collections::HashSet;
use std::time::Duration;

const SMTP_TIMEOUT: Duration = Duration::from_secs(10);
const SENDER_NAME: &str = "Model Ferry 模渡";

pub async fn send_plain_text(
    config: &Config,
    recipients: Vec<String>,
    subject: String,
    body: String,
) -> Result<(), String> {
    let smtp = config.smtp.clone();
    tokio::task::spawn_blocking(move || {
        let smtp = smtp.ok_or_else(|| "SMTP is not configured".to_owned())?;
        send_plain_text_blocking(&smtp, &recipients, &subject, &body)
    })
    .await
    .map_err(|error| format!("mail task failed: {error}"))?
}

fn send_plain_text_blocking(
    smtp: &SmtpConfig,
    recipients: &[String],
    subject: &str,
    body: &str,
) -> Result<(), String> {
    let from_address: Address = smtp
        .from
        .parse()
        .map_err(|error| format!("invalid SMTP_FROM: {error}"))?;
    let mut seen = HashSet::new();
    let mut mailboxes = Vec::new();
    for recipient in recipients {
        let candidate = recipient.trim();
        if candidate.is_empty() || !seen.insert(candidate.to_ascii_lowercase()) {
            continue;
        }
        let address: Address = candidate
            .parse()
            .map_err(|error| format!("invalid recipient address: {error}"))?;
        mailboxes.push(Mailbox::new(None, address));
    }
    if mailboxes.is_empty() {
        return Err("no recipients provided".to_owned());
    }
    let mut builder = Message::builder()
        .from(Mailbox::new(Some(SENDER_NAME.to_owned()), from_address))
        .subject(subject)
        .header(ContentType::TEXT_PLAIN)
        .date_now();
    for mailbox in mailboxes {
        builder = builder.to(mailbox);
    }
    let email = builder
        .body(body.to_owned())
        .map_err(|error| format!("failed to build email: {error}"))?;

    let transport = match smtp.tls {
        SmtpTlsMode::Tls => SmtpTransport::relay(&smtp.host),
        SmtpTlsMode::StartTls => SmtpTransport::starttls_relay(&smtp.host),
        SmtpTlsMode::None => Ok(SmtpTransport::builder_dangerous(&smtp.host)),
    }
    .map_err(|error| format!("failed to configure SMTP transport: {error}"))?;
    let mut transport = transport.port(smtp.port).timeout(Some(SMTP_TIMEOUT));
    if let (Some(username), Some(password)) = (&smtp.username, &smtp.password) {
        transport = transport.credentials(Credentials::new(
            username.clone(),
            password.expose().to_owned(),
        ));
    }
    transport
        .build()
        .send(&email)
        .map(|_| ())
        .map_err(|error| format!("SMTP delivery failed: {error}"))
}
