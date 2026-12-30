use crate::modules::common::like_pattern;
use chrono::{DateTime, Duration, FixedOffset, TimeZone, Utc};

pub const DEFAULT_OVERVIEW_DAYS: i64 = 7;
pub const DEFAULT_REPORT_DAYS: i64 = 30;
pub const MAX_RANGE_DAYS: i64 = 366;
pub const MAX_PAGE_SIZE: i64 = 100;

/// Asia/Shanghai 固定 UTC+8（无夏令时）。
const SHANGHAI_OFFSET_SECONDS: i32 = 8 * 3600;

/// 缺省时间窗口策略。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefaultRange {
    /// 不补默认窗口（请求日志）：`from`/`to` 均可不传；仅传 `from` 时 `to = now`。
    None,
    /// 缺省 `from = now - n 天`、`to = now`。
    Days(i64),
    /// `from`/`to` 均未传时默认 Asia/Shanghai 今天 00:00:00 ~ 次日 00:00:00；
    /// 仅传其一保持既有 7 天默认补全。
    TodayShanghai,
}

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
/// - `DefaultRange::TodayShanghai`：`from`/`to` 均未传时默认 Asia/Shanghai（固定 UTC+8）今天
///   00:00:00 ~ 次日 00:00:00（按 `usage_requests.created_at` UTC 比较；`to` 取次日零点前 1 微秒以适配闭区间 `<=`）；
/// - `DefaultRange::Days(n)`：缺省 `from = now - n 天`、`to = now`；
/// - `DefaultRange::None`（requests）：`from`/`to` 均可不传；只传 `from` 时 `to = now`；
/// - 显式 `from`/`to` 原样生效；`from > to` 或跨度超过 366 天返回 `None`（映射 400）。
pub fn parse_time_range(
    from: Option<&str>,
    to: Option<&str>,
    default: DefaultRange,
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
    if default == DefaultRange::TodayShanghai && from.is_none() && to.is_none() {
        let (start, next_start) = shanghai_day_bounds(now);
        from = Some(start);
        // SQL 使用闭区间 `created_at <= to`：覆盖当天 23:59:59.999999、排除次日 00:00:00。
        to = Some(next_start - Duration::microseconds(1));
    } else {
        let default_days = match default {
            DefaultRange::None => None,
            DefaultRange::Days(days) => Some(days),
            DefaultRange::TodayShanghai => Some(DEFAULT_OVERVIEW_DAYS),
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
    }
    if let (Some(start), Some(end)) = (from, to) {
        if start > end || end - start > Duration::days(MAX_RANGE_DAYS) {
            return None;
        }
    }
    Some(TimeRange { from, to })
}

/// 返回 `now` 所在 Asia/Shanghai 自然日的 `[当天 00:00 UTC, 次日 00:00 UTC)`。
fn shanghai_day_bounds(now: DateTime<Utc>) -> (DateTime<Utc>, DateTime<Utc>) {
    let offset =
        FixedOffset::east_opt(SHANGHAI_OFFSET_SECONDS).expect("UTC+8 is a valid fixed offset");
    let local_date = now.with_timezone(&offset).date_naive();
    let start_local = local_date
        .and_hms_opt(0, 0, 0)
        .expect("midnight is a valid time");
    let start = offset
        .from_local_datetime(&start_local)
        .single()
        .expect("fixed offset local time is unambiguous")
        .with_timezone(&Utc);
    (start, start + Duration::days(1))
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

pub fn cache_hit_rate(cached_input_tokens: i64, cache_input_tokens: i64) -> f64 {
    if cache_input_tokens <= 0 {
        0.0
    } else {
        cached_input_tokens.clamp(0, cache_input_tokens) as f64 / cache_input_tokens as f64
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

    fn utc(raw: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(raw)
            .unwrap()
            .with_timezone(&Utc)
    }

    #[test]
    fn time_range_defaults_per_surface() {
        let now = now();
        // now = 2026-12-25T12:00:00Z = 上海 2026-12-25 20:00
        let overview = parse_time_range(None, None, DefaultRange::TodayShanghai, now).unwrap();
        assert_eq!(overview.from, Some(utc("2026-12-24T16:00:00Z")));
        assert_eq!(
            overview.to,
            Some(utc("2026-12-25T16:00:00Z") - Duration::microseconds(1))
        );
        let report =
            parse_time_range(None, None, DefaultRange::Days(DEFAULT_REPORT_DAYS), now).unwrap();
        assert_eq!(report.from, Some(now - Duration::days(30)));
        assert_eq!(report.to, Some(now));
        let requests = parse_time_range(None, None, DefaultRange::None, now).unwrap();
        assert_eq!(requests.from, None);
        assert_eq!(requests.to, None);
        let open_start = parse_time_range(
            Some("2026-12-01T00:00:00+08:00"),
            None,
            DefaultRange::None,
            now,
        )
        .unwrap();
        assert_eq!(open_start.from, Some(utc("2026-11-30T16:00:00Z")));
        assert_eq!(open_start.to, Some(now));
    }

    #[test]
    fn cache_hit_rate_uses_cache_input_denominator() {
        assert_eq!(cache_hit_rate(0, 0), 0.0);
        assert_eq!(cache_hit_rate(40, 100), 0.4);
        assert_eq!(cache_hit_rate(120, 100), 1.0);
        assert_eq!(cache_hit_rate(-5, 100), 0.0);
    }

    #[test]
    fn overview_default_today_uses_shanghai_boundaries() {
        // UTC 15:59:59 = 上海 23:59:59（仍属当天）
        let late = parse_time_range(
            None,
            None,
            DefaultRange::TodayShanghai,
            utc("2026-12-25T15:59:59Z"),
        )
        .unwrap();
        assert_eq!(late.from, Some(utc("2026-12-24T16:00:00Z")));
        assert_eq!(
            late.to,
            Some(utc("2026-12-25T16:00:00Z") - Duration::microseconds(1))
        );
        // UTC 16:00:00 = 上海次日 00:00:00，默认窗口翻到新的一天
        let midnight = parse_time_range(
            None,
            None,
            DefaultRange::TodayShanghai,
            utc("2026-12-25T16:00:00Z"),
        )
        .unwrap();
        assert_eq!(midnight.from, Some(utc("2026-12-25T16:00:00Z")));
        assert_eq!(
            midnight.to,
            Some(utc("2026-12-26T16:00:00Z") - Duration::microseconds(1))
        );
        // 闭区间边界：当天 23:59:59 包含、次日 00:00:00 排除
        let start = late.from.unwrap();
        let end = late.to.unwrap();
        assert!(utc("2026-12-25T15:59:59Z") >= start && utc("2026-12-25T15:59:59Z") <= end);
        assert!(utc("2026-12-25T15:59:59.999999Z") <= end);
        assert!(utc("2026-12-25T16:00:00Z") > end);
    }

    #[test]
    fn overview_explicit_and_partial_ranges_unchanged() {
        let now = now();
        // 显式 from/to 原样生效（含时区换算）
        let explicit = parse_time_range(
            Some("2026-12-25T00:00:00+08:00"),
            Some("2026-12-25T12:00:00+08:00"),
            DefaultRange::TodayShanghai,
            now,
        )
        .unwrap();
        assert_eq!(explicit.from, Some(utc("2026-12-24T16:00:00Z")));
        assert_eq!(explicit.to, Some(utc("2026-12-25T04:00:00Z")));
        // 仅 from / 仅 to 保持既有 7 天默认补全
        let only_from = parse_time_range(
            Some("2026-12-01T00:00:00Z"),
            None,
            DefaultRange::TodayShanghai,
            now,
        )
        .unwrap();
        assert_eq!(only_from.from, Some(utc("2026-12-01T00:00:00Z")));
        assert_eq!(only_from.to, Some(now));
        let only_to = parse_time_range(
            None,
            Some("2026-12-20T00:00:00Z"),
            DefaultRange::TodayShanghai,
            now,
        )
        .unwrap();
        assert_eq!(
            only_to.from,
            Some(now - Duration::days(DEFAULT_OVERVIEW_DAYS))
        );
        assert_eq!(only_to.to, Some(utc("2026-12-20T00:00:00Z")));
    }

    #[test]
    fn time_range_rejects_inverted_excessive_and_invalid() {
        let now = now();
        assert!(parse_time_range(
            Some("2026-12-25T00:00:00Z"),
            Some("2026-12-24T00:00:00Z"),
            DefaultRange::None,
            now
        )
        .is_none());
        assert!(parse_time_range(
            Some("2026-12-25T00:00:00Z"),
            Some("2026-12-24T00:00:00Z"),
            DefaultRange::TodayShanghai,
            now
        )
        .is_none());
        assert!(parse_time_range(
            Some("2025-12-23T00:00:00Z"),
            Some("2026-12-25T00:00:00Z"),
            DefaultRange::None,
            now
        )
        .is_none());
        assert!(parse_time_range(
            Some("2025-12-24T00:00:00Z"),
            Some("2026-12-25T00:00:00Z"),
            DefaultRange::None,
            now
        )
        .is_some());
        assert!(parse_time_range(Some("2026-12-25"), None, DefaultRange::None, now).is_none());
        assert!(parse_time_range(None, Some("not-a-date"), DefaultRange::Days(7), now).is_none());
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
