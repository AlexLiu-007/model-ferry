use chrono::{DateTime, FixedOffset, Utc};

const BRAND: &str = "Model Ferry 模渡";
const BEIJING_OFFSET_SECONDS: i32 = 8 * 3600;
const MICRO_PER_CENT: u64 = 10_000;
const CENTS_PER_YUAN: u64 = 100;

pub fn format_beijing_time(value: DateTime<Utc>) -> String {
    let offset = FixedOffset::east_opt(BEIJING_OFFSET_SECONDS).expect("valid offset");
    format!(
        "{}（北京时间）",
        value.with_timezone(&offset).format("%Y-%m-%d %H:%M")
    )
}

fn group_thousands(value: u64) -> String {
    let digits = value.to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    grouped
}

pub fn format_cny_micro(amount: i64) -> String {
    let negative = amount < 0;
    let absolute = amount.unsigned_abs();
    let cents = absolute / MICRO_PER_CENT;
    let yuan = cents / CENTS_PER_YUAN;
    let fraction = cents % CENTS_PER_YUAN;
    format!(
        "{}¥{}.{fraction:02}",
        if negative { "-" } else { "" },
        group_thousands(yuan)
    )
}

pub fn tenant_register_code(email: &str, code: &str, ttl_minutes: i64) -> (String, String) {
    (
        "【Model Ferry】租户注册邮箱验证码".to_owned(),
        format!(
            "您好：\n\n\
             您正在注册 Model Ferry 模渡租户管理员账号。\n\
             注册邮箱：{email}\n\n\
             邮箱验证码：{code}\n\n\
             验证码 {ttl_minutes} 分钟内有效，仅可使用一次。\n\
             请勿将验证码转发给他人。如非本人操作，请忽略本邮件。\n\n\
             {BRAND}\n"
        ),
    )
}

pub fn member_register_code(
    tenant_name: &str,
    email: &str,
    code: &str,
    ttl_minutes: i64,
) -> (String, String) {
    (
        "【Model Ferry】成员邀请注册验证码".to_owned(),
        format!(
            "您好：\n\n\
             你已收到租户「{tenant_name}」的成员邀请，正在使用邮箱 {email} 完成注册。\n\n\
             邮箱验证码：{code}\n\n\
             验证码 {ttl_minutes} 分钟内有效，仅可使用一次。\n\
             请勿将验证码转发给他人。如非本人操作，请忽略本邮件。\n\n\
             请返回邀请页面继续完成注册。\n\
             {BRAND}\n"
        ),
    )
}

pub fn portal_login_code(code: &str, ttl_minutes: i64) -> (String, String) {
    (
        "【Model Ferry】租户门户登录验证码".to_owned(),
        format!(
            "您好：\n\n\
             您正在登录 Model Ferry 模渡租户门户。\n\n\
             登录验证码：{code}\n\n\
             验证码 {ttl_minutes} 分钟内有效，仅可使用一次。\n\
             请勿将验证码转发给他人。如非本人操作，请忽略本邮件。\n\n\
             {BRAND}\n"
        ),
    )
}

pub fn recharge_pending_admin(
    tenant_name: &str,
    submitted_by_name: &str,
    submitted_by_email: &str,
    amount_micro: i64,
    transfer_ref: &str,
    submitted_at: DateTime<Utc>,
) -> (String, String) {
    (
        "【Model Ferry】新的待审核充值申请".to_owned(),
        format!(
            "您好：\n\n\
             门户有新的充值申请等待审核：\n\n\
             租户：{tenant_name}\n\
             申请人：{submitted_by_name}（{submitted_by_email}）\n\
             充值金额：{}\n\
             转账流水号：{transfer_ref}\n\
             提交时间：{}\n\n\
             请登录 Model Ferry 模渡管理端「充值审核」处理。\n\n\
             {BRAND}\n",
            format_cny_micro(amount_micro),
            format_beijing_time(submitted_at)
        ),
    )
}

pub fn recharge_approved(
    tenant_name: &str,
    amount_micro: i64,
    transfer_ref: &str,
    reviewed_at: DateTime<Utc>,
) -> (String, String) {
    (
        "【Model Ferry】充值申请已通过".to_owned(),
        format!(
            "您好：\n\n\
             您的充值申请已审核通过，充值金额已计入账户余额。\n\n\
             租户：{tenant_name}\n\
             充值金额：{}\n\
             转账流水号：{transfer_ref}\n\
             审核时间：{}\n\n\
             感谢您使用 Model Ferry 模渡。\n\n\
             {BRAND}\n",
            format_cny_micro(amount_micro),
            format_beijing_time(reviewed_at)
        ),
    )
}

pub fn recharge_rejected(
    tenant_name: &str,
    amount_micro: i64,
    transfer_ref: &str,
    reviewed_at: DateTime<Utc>,
    review_remark: &str,
) -> (String, String) {
    (
        "【Model Ferry】充值申请未通过".to_owned(),
        format!(
            "您好：\n\n\
             很抱歉，您的充值申请未通过审核。\n\n\
             租户：{tenant_name}\n\
             充值金额：{}\n\
             转账流水号：{transfer_ref}\n\
             审核时间：{}\n\
             驳回原因：{review_remark}\n\n\
             请核对转账信息与凭证后可重新提交申请；如有疑问请联系平台管理员。\n\n\
             {BRAND}\n",
            format_cny_micro(amount_micro),
            format_beijing_time(reviewed_at)
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn fixed_time() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 30, 7, 5, 0)
            .single()
            .expect("valid time")
    }

    #[test]
    fn cny_format_groups_digits_and_uses_two_decimals() {
        assert_eq!(format_cny_micro(0), "¥0.00");
        assert_eq!(format_cny_micro(10_000), "¥0.01");
        assert_eq!(format_cny_micro(100_500_000), "¥100.50");
        assert_eq!(format_cny_micro(1_234_560_000), "¥1,234.56");
        assert_eq!(format_cny_micro(-300_000), "-¥0.30");
    }

    #[test]
    fn verification_code_templates_match_approved_copy() {
        let (subject, body) = portal_login_code("123456", 10);
        assert_eq!(subject, "【Model Ferry】租户门户登录验证码");
        assert!(body.contains("登录验证码：123456"));
        assert!(body.contains("10 分钟内有效"));

        let (subject, body) = tenant_register_code("owner@acme.test", "654321", 10);
        assert_eq!(subject, "【Model Ferry】租户注册邮箱验证码");
        assert!(body.contains("注册邮箱：owner@acme.test"));
        assert!(body.contains("邮箱验证码：654321"));

        let (subject, body) = member_register_code("Acme", "member@acme.test", "112233", 10);
        assert_eq!(subject, "【Model Ferry】成员邀请注册验证码");
        assert!(body.contains("租户「Acme」"));
        assert!(body.contains("member@acme.test"));
        assert!(body.contains("邮箱验证码：112233"));
    }

    #[test]
    fn recharge_templates_include_order_details_and_beijing_time() {
        let now = fixed_time();
        let (subject, body) = recharge_pending_admin(
            "Acme",
            "Owner",
            "owner@acme.test",
            100_500_000,
            "TR-001",
            now,
        );
        assert_eq!(subject, "【Model Ferry】新的待审核充值申请");
        assert!(body.contains("租户：Acme"));
        assert!(body.contains("申请人：Owner（owner@acme.test）"));
        assert!(body.contains("充值金额：¥100.50"));
        assert!(body.contains("转账流水号：TR-001"));
        assert!(body.contains("提交时间：2026-12-30 15:05（北京时间）"));

        let (subject, body) = recharge_approved("Acme", 1_234_560_000, "TR-002", now);
        assert_eq!(subject, "【Model Ferry】充值申请已通过");
        assert!(body.contains("充值金额：¥1,234.56"));
        assert!(body.contains("审核时间：2026-12-30 15:05（北京时间）"));

        let (subject, body) = recharge_rejected("Acme", 100_500_000, "TR-003", now, "未到账");
        assert_eq!(subject, "【Model Ferry】充值申请未通过");
        assert!(body.contains("驳回原因：未到账"));
    }
}
