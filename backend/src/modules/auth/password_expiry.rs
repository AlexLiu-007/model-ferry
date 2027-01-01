use chrono::{DateTime, Duration, Utc};
use serde::Serialize;

/// 密码默认有效期（天）。
pub const PASSWORD_VALIDITY_DAYS: i64 = 30;
/// 到期前多久开始提醒用户修改密码（天）：仅在剩余最后 5 天进入提醒窗口。
pub const PASSWORD_REMINDER_DAYS: i64 = 5;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PasswordExpiryView {
    pub expires_at: DateTime<Utc>,
    pub days_remaining: i64,
    pub expired: bool,
    pub reminder_due: bool,
    pub must_change: bool,
    pub change_required: bool,
}

/// 计算前端展示/登录提示所需的密码生命周期状态。
/// `expires_at` 为空（例如从未设置密码的旧租户用户）返回 None。
pub fn view(
    expires_at: Option<DateTime<Utc>>,
    must_change: bool,
    now: DateTime<Utc>,
) -> Option<PasswordExpiryView> {
    let expires_at = expires_at?;
    let expired = expires_at <= now;
    let days_remaining = if expired {
        0
    } else {
        let seconds = (expires_at - now).num_seconds();
        (seconds + 86_399) / 86_400
    };
    let reminder_days = std::env::var("PASSWORD_REMINDER_DAYS")
        .ok()
        .and_then(|value| value.trim().parse::<i64>().ok())
        .filter(|value| (0..=365).contains(value))
        .unwrap_or(PASSWORD_REMINDER_DAYS);
    let reminder_due = expired || expires_at <= now + Duration::days(reminder_days);
    Some(PasswordExpiryView {
        expires_at,
        days_remaining,
        expired,
        reminder_due,
        must_change,
        change_required: expired || must_change,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn fixed_now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 31, 12, 0, 0).unwrap()
    }

    #[test]
    fn active_password_outside_reminder_window() {
        let now = fixed_now();
        let expiry = view(Some(now + Duration::days(30)), false, now).expect("expiry");
        assert!(!expiry.expired);
        assert!(!expiry.reminder_due);
        assert!(!expiry.change_required);
        assert_eq!(expiry.days_remaining, 30);

        let expiry = view(Some(now + Duration::days(6)), false, now).expect("expiry");
        assert!(!expiry.reminder_due);
        assert_eq!(expiry.days_remaining, 6);
    }

    #[test]
    fn password_within_reminder_window_is_due() {
        let now = fixed_now();
        let expiry = view(Some(now + Duration::days(5)), false, now).expect("expiry");
        assert!(!expiry.expired);
        assert!(expiry.reminder_due);
        assert!(!expiry.change_required);
        assert_eq!(expiry.days_remaining, 5);

        let expiry = view(
            Some(now + Duration::days(3) + Duration::hours(1)),
            false,
            now,
        )
        .expect("expiry");
        assert_eq!(expiry.days_remaining, 4);
    }

    #[test]
    fn expired_or_reset_password_requires_change() {
        let now = fixed_now();
        let expired = view(Some(now - Duration::seconds(1)), false, now).expect("expiry");
        assert!(expired.expired);
        assert!(expired.reminder_due);
        assert!(expired.change_required);
        assert_eq!(expired.days_remaining, 0);

        let reset = view(Some(now + Duration::days(30)), true, now).expect("expiry");
        assert!(!reset.expired);
        assert!(reset.must_change);
        assert!(reset.change_required);
    }

    #[test]
    fn missing_password_has_no_expiry_view() {
        assert!(view(None, false, fixed_now()).is_none());
    }
}
