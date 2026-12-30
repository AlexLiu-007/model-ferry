use crate::modules::channel_expiry::repository::{self, DueKey};
use crate::modules::mail;
use chrono::{DateTime, Utc};
use mf_config::Config;
use mf_store::DbPools;
use tracing::{error, info, warn};

#[derive(Debug, PartialEq, Eq)]
pub enum ScanOutcome {
    SkippedNoSmtp,
    NoDueKeys,
    SkippedNoRecipients { due_keys: usize },
    Sent { due_keys: usize, recipients: usize },
}

pub async fn scan_and_notify(
    pools: &DbPools,
    config: &Config,
    now: DateTime<Utc>,
) -> Result<ScanOutcome, String> {
    if config.smtp.is_none() {
        warn!("channel key expiry scan skipped: SMTP is not configured");
        return Ok(ScanOutcome::SkippedNoSmtp);
    }
    let pool = pools.writer();
    let due_keys = repository::list_due_keys(pool, now, config.channel_key_expiry_remind_days)
        .await
        .map_err(|error| format!("failed to load due channel keys: {error}"))?;
    if due_keys.is_empty() {
        info!("channel key expiry scan: no due keys");
        return Ok(ScanOutcome::NoDueKeys);
    }
    let recipients = repository::list_admin_recipients(pool)
        .await
        .map_err(|error| format!("failed to load admin recipients: {error}"))?;
    if recipients.is_empty() {
        warn!(
            due_keys = due_keys.len(),
            "channel key expiry reminder skipped: no active admin recipients"
        );
        return Ok(ScanOutcome::SkippedNoRecipients {
            due_keys: due_keys.len(),
        });
    }
    let (subject, body) = compose_email(&due_keys, now);
    let due_count = due_keys.len();
    let recipient_count = recipients.len();
    mail::send_plain_text(config, recipients, subject, body)
        .await
        .map_err(|error| {
            let redacted = mf_obs::redact_credentials(&error);
            error!(
                error = %redacted,
                due_keys = due_count,
                "failed to send channel key expiry reminder"
            );
            format!("failed to send channel key expiry reminder: {redacted}")
        })?;
    repository::record_reminders(pool, &due_keys)
        .await
        .map_err(|error| format!("failed to record channel key expiry reminders: {error}"))?;
    info!(
        due_keys = due_count,
        recipients = recipient_count,
        "channel key expiry reminder sent"
    );
    Ok(ScanOutcome::Sent {
        due_keys: due_count,
        recipients: recipient_count,
    })
}

pub fn compose_email(keys: &[DueKey], now: DateTime<Utc>) -> (String, String) {
    let subject = format!("【Model Ferry】渠道密钥即将过期提醒（{} 个）", keys.len());
    let mut body = String::from("您好：\n\n以下渠道密钥即将过期，请及时轮换或延长有效期：\n\n");
    for (index, key) in keys.iter().enumerate() {
        let expires_at = mail::templates::format_beijing_time(key.expires_at);
        let days = remaining_days(key.expires_at, now);
        body.push_str(&format!(
            "{}. 渠道：{}\n   密钥：{}（末 4 位：{}）\n   到期时间：{}，剩余 {} 天\n\n",
            index + 1,
            key.channel_name,
            key.label,
            key.secret_last4,
            expires_at,
            days
        ));
    }
    body.push_str("请登录 Model Ferry 模渡管理端处理。\n\nModel Ferry 模渡\n");
    (subject, body)
}

pub fn remaining_days(expires_at: DateTime<Utc>, now: DateTime<Utc>) -> i64 {
    let seconds = (expires_at - now).num_seconds();
    if seconds <= 0 {
        return 0;
    }
    (seconds + 86_399) / 86_400
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, TimeZone};
    use uuid::Uuid;

    #[test]
    fn compose_email_lists_key_details_and_remaining_days() {
        let now = Utc.with_ymd_and_hms(2026, 12, 25, 10, 0, 0).unwrap();
        assert_eq!(remaining_days(now + Duration::days(3), now), 3);
        assert_eq!(remaining_days(now + Duration::hours(73), now), 4);
        assert_eq!(remaining_days(now, now), 0);

        let keys = vec![DueKey {
            id: Uuid::nil(),
            channel_name: "主渠道".to_owned(),
            label: "default".to_owned(),
            secret_last4: "abcd".to_owned(),
            expires_at: now + Duration::days(3),
        }];
        let (subject, body) = compose_email(&keys, now);
        assert_eq!(subject, "【Model Ferry】渠道密钥即将过期提醒（1 个）");
        assert!(body.contains("1. 渠道：主渠道"));
        assert!(body.contains("密钥：default（末 4 位：abcd）"));
        assert!(body.contains("2026-12-28 18:00（北京时间），剩余 3 天"));
    }
}
