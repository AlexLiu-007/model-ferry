//! 账单报表 CSV 导出：UTF-8 BOM、中文表头、金额由 micro-CNY 换算为元（6 位小数）。

use crate::modules::usage::dto::{PortalUsageReportItem, UsageReportItem};
use crate::modules::usage::validation::GroupBy;

const UNIT_MICRO: i128 = 1_000_000;

const ADMIN_HEADER: &str =
    "租户,维度,请求数,输入Token,输出Token,总Token,消费金额(元),上游成本(元),毛利(元)";
const PORTAL_HEADER: &str = "维度,请求数,输入Token,输出Token,总Token,消费金额(元)";

pub fn format_micro_as_yuan(value: i64) -> String {
    let negative = value < 0;
    let absolute = (value as i128).abs();
    format!(
        "{}{}.{:06}",
        if negative { "-" } else { "" },
        absolute / UNIT_MICRO,
        absolute % UNIT_MICRO
    )
}

fn csv_field(raw: &str) -> String {
    if raw.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", raw.replace('"', "\"\""))
    } else {
        raw.to_owned()
    }
}

fn key_dimension(
    key_name: Option<&str>,
    key_prefix: Option<&str>,
    key_id: Option<&uuid::Uuid>,
) -> String {
    key_name
        .or(key_prefix)
        .map(str::to_owned)
        .or_else(|| key_id.map(|id| id.to_string()))
        .unwrap_or_default()
}

fn admin_dimension(item: &UsageReportItem, group_by: GroupBy) -> String {
    match group_by {
        GroupBy::Key => key_dimension(
            item.key_name.as_deref(),
            item.key_prefix.as_deref(),
            item.key_id.as_ref(),
        ),
        GroupBy::Tenant => item.tenant_name.clone().unwrap_or_default(),
        GroupBy::Model => item.model.clone().unwrap_or_default(),
        GroupBy::Channel => item.channel_name.clone().unwrap_or_default(),
    }
}

fn portal_dimension(item: &PortalUsageReportItem, group_by: GroupBy) -> String {
    match group_by {
        GroupBy::Key => key_dimension(
            item.key_name.as_deref(),
            item.key_prefix.as_deref(),
            item.key_id.as_ref(),
        ),
        GroupBy::Model => item.model.clone().unwrap_or_default(),
        GroupBy::Tenant => String::new(),
        GroupBy::Channel => String::new(),
    }
}

pub fn admin_report_csv(items: &[UsageReportItem], group_by: GroupBy) -> String {
    let mut output = String::from("\u{feff}");
    output.push_str(ADMIN_HEADER);
    output.push_str("\r\n");
    for item in items {
        let fields = [
            item.tenant_name.clone().unwrap_or_default(),
            admin_dimension(item, group_by),
            item.requests.to_string(),
            item.prompt_tokens.to_string(),
            item.completion_tokens.to_string(),
            item.total_tokens.to_string(),
            format_micro_as_yuan(item.cost_micro),
            format_micro_as_yuan(item.upstream_cost_micro),
            format_micro_as_yuan(item.profit_micro),
        ];
        output.push_str(
            &fields
                .iter()
                .map(|field| csv_field(field))
                .collect::<Vec<_>>()
                .join(","),
        );
        output.push_str("\r\n");
    }
    output
}

pub fn portal_report_csv(items: &[PortalUsageReportItem], group_by: GroupBy) -> String {
    let mut output = String::from("\u{feff}");
    output.push_str(PORTAL_HEADER);
    output.push_str("\r\n");
    for item in items {
        let fields = [
            portal_dimension(item, group_by),
            item.requests.to_string(),
            item.prompt_tokens.to_string(),
            item.completion_tokens.to_string(),
            item.total_tokens.to_string(),
            format_micro_as_yuan(item.cost_micro),
        ];
        output.push_str(
            &fields
                .iter()
                .map(|field| csv_field(field))
                .collect::<Vec<_>>()
                .join(","),
        );
        output.push_str("\r\n");
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    fn admin_item() -> UsageReportItem {
        UsageReportItem {
            key_id: None,
            key_prefix: None,
            key_name: Some("主Key,含\"引号\"".to_owned()),
            key_deleted: false,
            tenant_id: None,
            tenant_name: None,
            model: Some("gpt,4o".to_owned()),
            channel_id: None,
            channel_name: None,
            requests: 3,
            prompt_tokens: 100,
            completion_tokens: 20,
            total_tokens: 120,
            cost_micro: 1_234_567,
            upstream_cost_micro: 500_000,
            profit_micro: 734_567,
            sale_discount_bp_min: None,
            sale_discount_bp_max: None,
            sale_discount_source: None,
        }
    }

    #[test]
    fn yuan_conversion_keeps_six_decimals_and_sign() {
        assert_eq!(format_micro_as_yuan(0), "0.000000");
        assert_eq!(format_micro_as_yuan(1), "0.000001");
        assert_eq!(format_micro_as_yuan(1_234_567), "1.234567");
        assert_eq!(format_micro_as_yuan(-500_000), "-0.500000");
        assert_eq!(format_micro_as_yuan(i64::MIN), "-9223372036854.775808");
    }

    #[test]
    fn admin_csv_has_bom_chinese_header_and_escaped_dimension() {
        let csv = admin_report_csv(&[admin_item()], GroupBy::Key);
        assert!(csv.starts_with('\u{feff}'));
        let mut lines = csv.trim_start_matches('\u{feff}').lines();
        assert_eq!(lines.next(), Some(ADMIN_HEADER));
        let row = lines.next().expect("data row");
        assert_eq!(
            row,
            ",\"主Key,含\"\"引号\"\"\",3,100,20,120,1.234567,0.500000,0.734567"
        );
        assert_eq!(lines.next(), None);
    }

    #[test]
    fn portal_csv_has_only_dimension_counts_tokens_and_cost() {
        let item = PortalUsageReportItem {
            key_id: None,
            key_prefix: None,
            key_name: None,
            key_deleted: false,
            model: Some("gpt-4o".to_owned()),
            requests: 2,
            prompt_tokens: 10,
            completion_tokens: 5,
            total_tokens: 15,
            cost_micro: 2_000_000,
        };
        let csv = portal_report_csv(&[item], GroupBy::Model);
        let mut lines = csv.trim_start_matches('\u{feff}').lines();
        assert_eq!(lines.next(), Some(PORTAL_HEADER));
        assert_eq!(lines.next(), Some("gpt-4o,2,10,5,15,2.000000"));
        assert_eq!(lines.next(), None);
    }
}
