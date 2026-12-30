pub mod templates;

use lettre::message::{header, Mailbox, Message, MultiPart, SinglePart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::transport::smtp::SmtpTransport;
use lettre::{Address, Transport};
use mf_config::{Config, SmtpConfig, SmtpTlsMode};
use std::collections::HashSet;
use std::time::Duration;
use templates::EmailTemplate;

const SMTP_TIMEOUT: Duration = Duration::from_secs(10);
const SENDER_NAME: &str = "Model Ferry 模渡";
const LOGO_CID: &str = "<mf-logo>";
const LOGO_PNG: &[u8] =
    include_bytes!("../../../../frontend/apps/portal/public/brand/logo-icon-128.png");

pub async fn send_email(
    config: &Config,
    recipients: Vec<String>,
    template: EmailTemplate,
) -> Result<(), String> {
    let smtp = config.smtp.clone();
    tokio::task::spawn_blocking(move || {
        let smtp = smtp.ok_or_else(|| "SMTP is not configured".to_owned())?;
        send_email_blocking(&smtp, &recipients, &template)
    })
    .await
    .map_err(|error| format!("mail task failed: {error}"))?
}

fn send_email_blocking(
    smtp: &SmtpConfig,
    recipients: &[String],
    template: &EmailTemplate,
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
        .subject(&template.subject)
        .date_now();
    for mailbox in mailboxes {
        builder = builder.to(mailbox);
    }
    let logo_part = SinglePart::builder()
        .header(
            header::ContentType::parse("image/png")
                .map_err(|error| format!("invalid logo content type: {error}"))?,
        )
        .header(header::ContentDisposition::inline())
        .header(header::ContentId::from(LOGO_CID.to_owned()))
        .body(LOGO_PNG.to_vec());
    let multipart = MultiPart::related()
        .multipart(MultiPart::alternative_plain_html(
            template.plain.clone(),
            template.html.clone(),
        ))
        .singlepart(logo_part);
    let email = builder
        .multipart(multipart)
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
