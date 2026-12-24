use crate::modules::common::like_pattern;
use chrono::{DateTime, Duration, Utc};

pub const DEFAULT_OVERVIEW_DAYS: i64 = 7;
pub const DEFAULT_REPORT_DAYS: i64 = 30;
pub const MAX_RANGE_DAYS: i64 = 366;
pub const MAX_PAGE_SIZE: i64 = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimeRange {
    pub from: Option<DateTime<Utc>>,
    pub to: Option<DateTime<Utc>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupBy {
    Key,
    Tenant,
    Model,
    Channel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupBySurface {
    Admin,
    Portal,
}

/// 解析 `from`/`to`（RFC3339，必须带时区）并按接口面补默认窗口。
///
/// - `default_days = Some(n)`：缺省 `from = now - n 天`、`to = now`；
/// - `default_days = None`（requests）：`from`/`to` 均可不传；只传 `from` 时 `to = now`；
/// - `from > to` 或跨度超过 366 天返回 `None`（映射 400）。
pub fn parse_time_range(
    from: Option<&str>,
    to: Option<&str>,
    default_days: Option<i64>,
    now: DateTime<Utc>,
) -> Option<TimeRange> {
    let mut from = match from {
        Some(raw) => Some(parse_rfc3339(raw)?),
        None => None,
    };
    let mut to = match to {
        Some(raw) => Some(parse_rfc3339(raw)?),
        None => None,
    };
    match default_days {
        Some(days) => {
            if from.is_none() {
                from = Some(now - Duration::days(days));
            }
            if to.is_none() {
                to = Some(now);
            }
        }
        None => {
            if from.is_some() && to.is_none() {
                to = Some(now);
            }
        }
    }
    if let (Some(start), Some(end)) = (from, to) {
        if start > end || end - start > Duration::days(MAX_RANGE_DAYS) {
            return None;
        }
    }
    Some(TimeRange { from, to })
}

fn parse_rfc3339(raw: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(raw.trim())
        .ok()
        .map(|value| value.with_timezone(&Utc))
}

pub fn parse_group_by(value: Option<&str>, surface: GroupBySurface) -> Option<GroupBy> {
    let value = value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("key");
    match (surface, value) {
        (_, "key") => Some(GroupBy::Key),
        (_, "model") => Some(GroupBy::Model),
        (GroupBySurface::Admin, "tenant") => Some(GroupBy::Tenant),
        (GroupBySurface::Admin, "channel") => Some(GroupBy::Channel),
        _ => None,
    }
}

pub fn status_is_valid(status: &str) -> bool {
    matches!(status, "success" | "error" | "canceled")
}

pub fn pagination_offset(page: i64, page_size: i64) -> Option<i64> {
    if page < 1 || !(1..=MAX_PAGE_SIZE).contains(&page_size) {
        return None;
    }
    (page - 1).checked_mul(page_size)
}

pub fn normalize_keyword(keyword: Option<String>) -> Option<String> {
    let trimmed = keyword?.trim().to_owned();
    if trimmed.is_empty() {
        None
    } else {
        Some(like_pattern(&trimmed))
    }
}

pub fn profit_micro(cost_micro: i64, upstream_cost_micro: i64) -> i64 {
    cost_micro.saturating_sub(upstream_cost_micro)
}

pub fn success_rate(success_count: i64, requests: i64) -> f64 {
    if requests <= 0 {
        0.0
    } else {
        success_count.max(0) as f64 / requests as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-12-25T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc)
    }

    #[test]
    fn time_range_defaults_per_surface() {
        let now = now();
        let overview = parse_time_range(None, None, Some(DEFAULT_OVERVIEW_DAYS), now).unwrap();
        assert_eq!(overview.to, Some(now));
        assert_eq!(overview.from, Some(now - Duration::days(7)));
        let report = parse_time_range(None, None, Some(DEFAULT_REPORT_DAYS), now).unwrap();
        assert_eq!(report.from, Some(now - Duration::days(30)));
        let requests = parse_time_range(None, None, None, now).unwrap();
        assert_eq!(requests.from, None);
        assert_eq!(requests.to, None);
        let open_start =
            parse_time_range(Some("2026-12-01T00:00:00+08:00"), None, None, now).unwrap();
        assert_eq!(
            open_start.from,
            Some(
                DateTime::parse_from_rfc3339("2026-11-30T16:00:00Z")
                    .unwrap()
                    .with_timezone(&Utc)
            )
        );
        assert_eq!(open_start.to, Some(now));
    }

    #[test]
    fn time_range_rejects_inverted_excessive_and_invalid() {
        let now = now();
        assert!(parse_time_range(
            Some("2026-12-25T00:00:00Z"),
            Some("2026-12-24T00:00:00Z"),
            None,
            now
        )
        .is_none());
        assert!(parse_time_range(
            Some("2025-12-23T00:00:00Z"),
            Some("2026-12-25T00:00:00Z"),
            None,
            now
        )
        .is_none());
        assert!(parse_time_range(
            Some("2025-12-24T00:00:00Z"),
            Some("2026-12-25T00:00:00Z"),
            None,
            now
        )
        .is_some());
        assert!(parse_time_range(Some("2026-12-25"), None, None, now).is_none());
        assert!(parse_time_range(None, Some("not-a-date"), Some(7), now).is_none());
    }

    #[test]
    fn group_by_parses_admin_and_portal_surfaces() {
        assert_eq!(
            parse_group_by(None, GroupBySurface::Admin),
            Some(GroupBy::Key)
        );
        assert_eq!(
            parse_group_by(Some(""), GroupBySurface::Portal),
            Some(GroupBy::Key)
        );
        assert_eq!(
            parse_group_by(Some("tenant"), GroupBySurface::Admin),
            Some(GroupBy::Tenant)
        );
        assert_eq!(
            parse_group_by(Some("channel"), GroupBySurface::Admin),
            Some(GroupBy::Channel)
        );
        assert_eq!(
            parse_group_by(Some("model"), GroupBySurface::Admin),
            Some(GroupBy::Model)
        );
        assert_eq!(
            parse_group_by(Some("model"), GroupBySurface::Portal),
            Some(GroupBy::Model)
        );
        assert_eq!(parse_group_by(Some("tenant"), GroupBySurface::Portal), None);
        assert_eq!(
            parse_group_by(Some("channel"), GroupBySurface::Portal),
            None
        );
        assert_eq!(parse_group_by(Some("user"), GroupBySurface::Admin), None);
    }

    #[test]
    fn profit_micro_saturates() {
        assert_eq!(profit_micro(100, 40), 60);
        assert_eq!(profit_micro(40, 100), -60);
        assert_eq!(profit_micro(i64::MIN, 1), i64::MIN);
        assert_eq!(profit_micro(i64::MAX, -1), i64::MAX);
    }

    #[test]
    fn success_rate_empty_and_partial() {
        assert_eq!(success_rate(0, 0), 0.0);
        assert_eq!(success_rate(5, 0), 0.0);
        assert_eq!(success_rate(0, 4), 0.0);
        assert_eq!(success_rate(1, 2), 0.5);
        assert_eq!(success_rate(3, 3), 1.0);
    }

    #[test]
    fn pagination_bounds() {
        assert_eq!(pagination_offset(1, 20), Some(0));
        assert_eq!(pagination_offset(3, 100), Some(200));
        assert_eq!(pagination_offset(0, 20), None);
        assert_eq!(pagination_offset(1, 0), None);
        assert_eq!(pagination_offset(1, 101), None);
        assert_eq!(pagination_offset(-1, 20), None);
        assert_eq!(pagination_offset(i64::MAX, 100), None);
    }

    #[test]
    fn keyword_escapes_like_wildcards() {
        assert_eq!(normalize_keyword(None), None);
        assert_eq!(normalize_keyword(Some("   ".to_owned())), None);
        assert_eq!(
            normalize_keyword(Some(" req-1 ".to_owned())),
            Some("%req-1%".to_owned())
        );
        assert_eq!(
            normalize_keyword(Some(r"a%b_c\d".to_owned())),
            Some(r"%a\%b\_c\\d%".to_owned())
        );
    }

    #[test]
    fn status_allowlist() {
        assert!(status_is_valid("success"));
        assert!(status_is_valid("error"));
        assert!(status_is_valid("canceled"));
        assert!(!status_is_valid("cancelled"));
        assert!(!status_is_valid("SUCCESS"));
    }
}
