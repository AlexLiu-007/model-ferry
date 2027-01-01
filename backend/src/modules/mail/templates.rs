use chrono::{DateTime, FixedOffset, Utc};

const BRAND: &str = "Model Ferry 模渡";
const BEIJING_OFFSET_SECONDS: i32 = 8 * 3600;
const MICRO_PER_CENT: u64 = 10_000;
const CENTS_PER_YUAN: u64 = 100;
const FONT_STACK: &str =
    "-apple-system,BlinkMacSystemFont,'Segoe UI','PingFang SC','Hiragino Sans GB','Microsoft YaHei',Arial,sans-serif";
const LABEL_STYLE: &str =
    "padding:10px 0;border-bottom:1px solid #eef3f9;font-size:13px;color:#7a8ba1;white-space:nowrap;vertical-align:top;";
const VALUE_STYLE: &str =
    "padding:10px 0 10px 20px;border-bottom:1px solid #eef3f9;font-size:14px;color:#1f2d3d;font-weight:600;";

#[derive(Debug, Clone)]
pub struct EmailTemplate {
    pub subject: String,
    pub plain: String,
    pub html: String,
}

pub struct ChannelKeyExpiryItem<'a> {
    pub channel_name: &'a str,
    pub label: &'a str,
    pub secret_last4: &'a str,
    pub expires_at: DateTime<Utc>,
    pub remaining_days: i64,
}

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

fn escape_html(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            _ => escaped.push(ch),
        }
    }
    escaped
}

fn layout(title: &str, content: &str) -> String {
    format!(
        "<!DOCTYPE html>\n\
<html lang=\"zh-CN\">\n\
<head>\n\
<meta charset=\"utf-8\" />\n\
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\" />\n\
<title>{title}</title>\n\
</head>\n\
<body style=\"margin:0;padding:0;background-color:#eef6ff;font-family:{FONT_STACK};color:#334155;-webkit-font-smoothing:antialiased;\">\n\
<table role=\"presentation\" width=\"100%\" cellpadding=\"0\" cellspacing=\"0\" style=\"background-color:#eef6ff;background-image:radial-gradient(circle at 12% 14%,rgba(54,197,240,0.16),transparent 34%),radial-gradient(circle at 88% 84%,rgba(22,119,232,0.12),transparent 32%),linear-gradient(180deg,#f7fbff 0%,#eaf4ff 100%);padding:44px 16px;\">\n\
<tr><td align=\"center\">\n\
<table role=\"presentation\" width=\"580\" cellpadding=\"0\" cellspacing=\"0\" style=\"width:100%;max-width:580px;overflow:hidden;background-color:#ffffff;border:1px solid #d8e8fb;border-radius:20px;box-shadow:0 24px 60px rgba(16,43,80,0.12);\">\n\
<tr><td style=\"padding:28px 34px 24px;background-color:#f4faff;background-image:radial-gradient(circle at 86% 10%,rgba(54,197,240,0.24),transparent 36%),linear-gradient(158deg,#f6fbff 0%,#e9f4ff 62%,#eef8ff 100%);border-bottom:1px solid #dcebfb;text-align:left;\">\n\
<table role=\"presentation\" cellpadding=\"0\" cellspacing=\"0\" align=\"left\" style=\"margin:0;border-collapse:collapse;\">\n\
<tr>\n\
<td style=\"vertical-align:middle;padding:0 9px 0 0;\"><img src=\"cid:mf-logo\" width=\"30\" height=\"30\" alt=\"Model Ferry\" style=\"display:block;width:30px;height:30px;border:0;outline:none;\" /></td>\n\
<td style=\"vertical-align:middle;text-align:left;\"><div style=\"font-size:17px;line-height:1.1;font-weight:700;color:#102b50;letter-spacing:-0.02em;\">Model Ferry</div><div style=\"margin-top:3px;font-size:10px;line-height:1.1;font-weight:600;color:#4a6584;letter-spacing:0.28em;\">模渡</div></td>\n\
</tr>\n\
</table>\n\
<div style=\"clear:both;\"></div>\n\
<div style=\"margin-top:18px;font-size:21px;line-height:1.45;font-weight:700;color:#102b50;letter-spacing:-0.01em;\">{}</div>\n\
</td></tr>\n\
<tr><td style=\"padding:28px 34px 30px;\">\n\
<div style=\"font-size:14px;line-height:1.8;color:#334155;\">{content}</div>\n\
<div style=\"margin-top:28px;padding-top:18px;border-top:1px solid #eef4fb;font-size:12px;line-height:1.75;color:#7a8ba1;\">\n\
<div>此致，</div>\n\
<div style=\"margin-top:2px;color:#4a6584;font-weight:600;\">Model Ferry 模渡团队</div>\n\
<div style=\"margin-top:8px;color:#9aacbf;\">请不要直接回复此电子邮件；由系统自动发送。</div>\n\
</div>\n\
</td></tr>\n\
</table>\n\
</td></tr>\n\
</table>\n\
</body>\n\
</html>",
        escape_html(title)
    )
}

fn code_box(label: &str, code: &str) -> String {
    format!(
        "<div style=\"margin:20px 0;padding:17px 20px;border:1px solid #cfe3fa;border-radius:12px;background-color:#f4faff;text-align:center;\">\
<div style=\"font-size:12px;letter-spacing:0.08em;color:#55708f;\">{}</div>\
<div style=\"margin-top:8px;font-family:'SFMono-Regular',Consolas,Menlo,monospace;font-size:30px;font-weight:700;letter-spacing:0.18em;color:#1677e8;\">{}</div>\
</div>",
        escape_html(label),
        escape_html(code)
    )
}

fn details_table(rows: &[(&str, String)]) -> String {
    let mut body = String::new();
    for (label, value) in rows {
        body.push_str(&format!(
            "<tr><td style=\"{LABEL_STYLE}\">{}</td><td style=\"{VALUE_STYLE}\">{}</td></tr>",
            escape_html(label),
            escape_html(value)
        ));
    }
    format!(
        "<table role=\"presentation\" width=\"100%\" cellpadding=\"0\" cellspacing=\"0\" style=\"margin:18px 0 22px;border-top:1px solid #eef3f9;\">{body}</table>"
    )
}

pub fn tenant_register_code(email: &str, code: &str, ttl_minutes: i64) -> EmailTemplate {
    let subject = "【Model Ferry】租户注册邮箱验证码".to_owned();
    let plain = format!(
        "您好：\n\n\
         您正在注册 Model Ferry 模渡租户管理员账号。\n\
         注册邮箱：{email}\n\n\
         邮箱验证码：{code}\n\n\
         验证码 {ttl_minutes} 分钟内有效，仅可使用一次。\n\
         请勿将验证码转发给他人。如非本人操作，请忽略本邮件。\n\n\
         {BRAND}\n"
    );
    let content = format!(
        "<p style=\"margin:0 0 14px;\">您好：</p>\
<p style=\"margin:0 0 12px;\">您正在注册 <strong>Model Ferry 模渡</strong>租户管理员账号。</p>\
<p style=\"margin:0 0 4px;color:#7a8ba1;font-size:13px;\">注册邮箱：{}</p>\
{}\
<p style=\"margin:0;color:#64748b;font-size:13px;\">验证码 {} 分钟内有效，仅可使用一次。<br />请勿将验证码转发给他人。如非本人操作，请忽略本邮件。</p>",
        escape_html(email),
        code_box("邮箱验证码", code),
        ttl_minutes
    );
    EmailTemplate {
        subject: subject.clone(),
        plain,
        html: layout("租户注册验证码", &content),
    }
}

pub fn member_register_code(
    tenant_name: &str,
    email: &str,
    code: &str,
    ttl_minutes: i64,
    invite_url: Option<&str>,
) -> EmailTemplate {
    let subject = "【Model Ferry】成员邀请注册验证码".to_owned();
    let invite_plain = match invite_url {
        Some(url) => format!("邀请链接：{url}\n\n请打开邀请链接继续完成注册。\n"),
        None => "请返回邀请页面继续完成注册。\n".to_owned(),
    };
    let plain = format!(
        "您好：\n\n\
         你已收到租户「{tenant_name}」的成员邀请，正在使用邮箱 {email} 完成注册。\n\n\
         邮箱验证码：{code}\n\n\
         验证码 {ttl_minutes} 分钟内有效，仅可使用一次。\n\
         请勿将验证码转发给他人。如非本人操作，请忽略本邮件。\n\n\
         {invite_plain}\n\
         {BRAND}\n"
    );
    let invite_html = match invite_url {
        Some(url) => {
            let safe_url = escape_html(url);
            format!(
                "<div style=\"margin:24px 0 18px;text-align:center;\">\
<a href=\"{safe_url}\" style=\"display:inline-block;padding:11px 30px;border-radius:8px;background-color:#1677e8;background-image:linear-gradient(90deg,#1677e8 0%,#36c5f0 100%);color:#ffffff;font-size:14px;font-weight:600;text-decoration:none;line-height:1.4;\">接受邀请并注册</a>\
</div>\
<p style=\"margin:0;font-size:12px;line-height:1.7;color:#9ca3af;word-break:break-all;\">如果按钮无法点击，请复制链接到浏览器打开：<br /><a href=\"{safe_url}\" style=\"color:#1677e8;text-decoration:none;\">{safe_url}</a></p>"
            )
        }
        None => "<p style=\"margin:0;font-size:12px;line-height:1.7;color:#9ca3af;\">请返回邀请页面继续完成注册。</p>".to_owned(),
    };
    let content = format!(
        "<p style=\"margin:0 0 14px;\">您好：</p>\
<p style=\"margin:0 0 12px;\">你已收到租户「<strong>{}</strong>」的成员邀请，正在使用邮箱 {} 完成注册。</p>\
{}\
<p style=\"margin:0;color:#9ca3af;font-size:12px;line-height:1.7;\">验证码 {} 分钟内有效，仅可使用一次。<br />请勿将验证码转发给他人。如非本人操作，请忽略本邮件。</p>\
{invite_html}",
        escape_html(tenant_name),
        escape_html(email),
        code_box("邮箱验证码", code),
        ttl_minutes
    );
    EmailTemplate {
        subject: subject.clone(),
        plain,
        html: layout("成员邀请验证码", &content),
    }
}

pub fn portal_login_code(code: &str, ttl_minutes: i64) -> EmailTemplate {
    let subject = "【Model Ferry】租户门户登录验证码".to_owned();
    let plain = format!(
        "您好：\n\n\
         您正在登录 Model Ferry 模渡租户门户。\n\n\
         登录验证码：{code}\n\n\
         验证码 {ttl_minutes} 分钟内有效，仅可使用一次。\n\
         请勿将验证码转发给他人。如非本人操作，请忽略本邮件。\n\n\
         {BRAND}\n"
    );
    let content = format!(
        "<p style=\"margin:0 0 14px;\">您好：</p>\
<p style=\"margin:0 0 12px;\">您正在登录 <strong>Model Ferry 模渡</strong>租户门户。</p>\
{}\
<p style=\"margin:0;color:#64748b;font-size:13px;\">验证码 {} 分钟内有效，仅可使用一次。<br />请勿将验证码转发给他人。如非本人操作，请忽略本邮件。</p>",
        code_box("登录验证码", code),
        ttl_minutes
    );
    EmailTemplate {
        subject: subject.clone(),
        plain,
        html: layout("门户登录验证码", &content),
    }
}

pub fn channel_key_expiry(items: &[ChannelKeyExpiryItem<'_>]) -> EmailTemplate {
    let subject = format!("【Model Ferry】渠道密钥即将过期提醒（{} 个）", items.len());
    let mut plain = String::from("您好：\n\n以下渠道密钥即将过期，请及时轮换或延长有效期：\n\n");
    let mut cards = String::new();
    for item in items {
        let expires_at = format_beijing_time(item.expires_at);
        plain.push_str(&format!(
            "- 渠道：{}\n  密钥：{}（末 4 位：{}）\n  到期时间：{}，剩余 {} 天\n\n",
            item.channel_name, item.label, item.secret_last4, expires_at, item.remaining_days
        ));
        cards.push_str(&format!(
            "<div style=\"margin:14px 0;padding:2px 18px;border:1px solid #dce8f7;border-radius:12px;background-color:#f8fbff;\">{}</div>",
            details_table(&[
                ("渠道", item.channel_name.to_owned()),
                ("密钥", format!("{}（末 4 位：{}）", item.label, item.secret_last4)),
                (
                    "到期时间",
                    format!("{}，剩余 {} 天", expires_at, item.remaining_days),
                ),
            ])
        ));
    }
    plain.push_str("请登录 Model Ferry 模渡管理端处理。\n\nModel Ferry 模渡\n");
    let content = format!(
        "<p style=\"margin:0 0 14px;\">您好：</p>\
<p style=\"margin:0 0 12px;\">以下渠道密钥即将过期，请及时轮换或延长有效期：</p>\
{cards}\
<p style=\"margin:18px 0 0;\">请登录 Model Ferry 模渡管理端处理。</p>"
    );
    EmailTemplate {
        subject: subject.clone(),
        plain,
        html: layout("渠道密钥即将过期提醒", &content),
    }
}

pub fn recharge_pending_admin(
    tenant_name: &str,
    submitted_by_name: &str,
    submitted_by_email: &str,
    amount_micro: i64,
    transfer_ref: &str,
    submitted_at: DateTime<Utc>,
) -> EmailTemplate {
    let subject = "【Model Ferry】新的待审核充值申请".to_owned();
    let amount = format_cny_micro(amount_micro);
    let submitted_at = format_beijing_time(submitted_at);
    let plain = format!(
        "您好：\n\n\
         门户有新的充值申请等待审核：\n\n\
         租户：{tenant_name}\n\
         申请人：{submitted_by_name}（{submitted_by_email}）\n\
         充值金额：{amount}\n\
         转账流水号：{transfer_ref}\n\
         提交时间：{submitted_at}\n\n\
         请登录 Model Ferry 模渡管理端「充值审核」处理。\n\n\
         {BRAND}\n"
    );
    let content = format!(
        "<p style=\"margin:0 0 14px;\">您好：</p>\
<p style=\"margin:0 0 4px;\">门户有新的充值申请等待审核：</p>\
{}\
<p style=\"margin:0;\">请登录 <strong>Model Ferry 模渡管理端「充值审核」</strong>处理。</p>",
        details_table(&[
            ("租户", tenant_name.to_owned()),
            (
                "申请人",
                format!("{submitted_by_name}（{submitted_by_email}）"),
            ),
            ("充值金额", amount),
            ("转账流水号", transfer_ref.to_owned()),
            ("提交时间", submitted_at),
        ])
    );
    EmailTemplate {
        subject: subject.clone(),
        plain,
        html: layout("新的待审核充值申请", &content),
    }
}

pub fn recharge_approved(
    tenant_name: &str,
    amount_micro: i64,
    transfer_ref: &str,
    reviewed_at: DateTime<Utc>,
) -> EmailTemplate {
    let subject = "【Model Ferry】充值申请已通过".to_owned();
    let amount = format_cny_micro(amount_micro);
    let reviewed_at = format_beijing_time(reviewed_at);
    let plain = format!(
        "您好：\n\n\
         您的充值申请已审核通过，充值金额已计入账户余额。\n\n\
         租户：{tenant_name}\n\
         充值金额：{amount}\n\
         转账流水号：{transfer_ref}\n\
         审核时间：{reviewed_at}\n\n\
         感谢您使用 Model Ferry 模渡。\n\n\
         {BRAND}\n"
    );
    let content = format!(
        "<p style=\"margin:0 0 14px;\">您好：</p>\
<p style=\"margin:0 0 4px;\">您的充值申请已审核通过，充值金额已计入账户余额。</p>\
{}\
<p style=\"margin:0;\">感谢您使用 <strong>Model Ferry 模渡</strong>。</p>",
        details_table(&[
            ("租户", tenant_name.to_owned()),
            ("充值金额", amount),
            ("转账流水号", transfer_ref.to_owned()),
            ("审核时间", reviewed_at),
        ])
    );
    EmailTemplate {
        subject: subject.clone(),
        plain,
        html: layout("充值申请已通过", &content),
    }
}

pub fn recharge_rejected(
    tenant_name: &str,
    amount_micro: i64,
    transfer_ref: &str,
    reviewed_at: DateTime<Utc>,
    review_remark: &str,
) -> EmailTemplate {
    let subject = "【Model Ferry】充值申请未通过".to_owned();
    let amount = format_cny_micro(amount_micro);
    let reviewed_at = format_beijing_time(reviewed_at);
    let plain = format!(
        "您好：\n\n\
         很抱歉，您的充值申请未通过审核。\n\n\
         租户：{tenant_name}\n\
         充值金额：{amount}\n\
         转账流水号：{transfer_ref}\n\
         审核时间：{reviewed_at}\n\
         驳回原因：{review_remark}\n\n\
         请核对转账信息与凭证后可重新提交申请；如有疑问请联系平台管理员。\n\n\
         {BRAND}\n"
    );
    let content = format!(
        "<p style=\"margin:0 0 14px;\">您好：</p>\
<p style=\"margin:0 0 4px;\">很抱歉，您的充值申请未通过审核。</p>\
{}\
<p style=\"margin:0;\">请核对转账信息与凭证后可重新提交申请；如有疑问请联系平台管理员。</p>",
        details_table(&[
            ("租户", tenant_name.to_owned()),
            ("充值金额", amount),
            ("转账流水号", transfer_ref.to_owned()),
            ("审核时间", reviewed_at),
            ("驳回原因", review_remark.to_owned()),
        ])
    );
    EmailTemplate {
        subject: subject.clone(),
        plain,
        html: layout("充值申请未通过", &content),
    }
}

pub fn password_reset(
    display_name: &str,
    email: &str,
    temporary_password: &str,
    portal_url: Option<&str>,
    test_mode: bool,
) -> EmailTemplate {
    let subject = if test_mode {
        "【Model Ferry】登录密码已重置（测试邮件）".to_owned()
    } else {
        "【Model Ferry】登录密码已重置".to_owned()
    };
    let portal_plain = match portal_url {
        Some(url) => format!("登录入口：{url}\n"),
        None => String::new(),
    };
    let test_plain = if test_mode {
        "这是一封模板测试邮件，临时密码仅用于展示，请勿用于登录。\n\n"
    } else {
        ""
    };
    let plain = format!(
        "您好，{display_name}：\n\n\
         您的 Model Ferry 模渡租户门户账号（{email}）密码已由管理员重置。\n\n\
         临时密码：{temporary_password}\n\n\
         请使用临时密码登录后立即修改密码；临时密码仅用于本次登录，不能长期使用。\n\
         {portal_plain}\
         如非本人操作，请立即联系管理员。\n\n\
         {test_plain}\
         {BRAND}\n"
    );
    let portal_html = match portal_url {
        Some(url) => {
            let safe_url = escape_html(url);
            format!(
                "<div style=\"margin:24px 0 18px;text-align:center;\">\
<a href=\"{safe_url}\" style=\"display:inline-block;padding:11px 30px;border-radius:8px;background-color:#1677e8;background-image:linear-gradient(90deg,#1677e8 0%,#36c5f0 100%);color:#ffffff;font-size:14px;font-weight:600;text-decoration:none;line-height:1.4;\">前往租户门户登录</a>\
</div>\
<p style=\"margin:0;font-size:12px;line-height:1.7;color:#9ca3af;word-break:break-all;\">如果按钮无法点击，请复制链接到浏览器打开：<br /><a href=\"{safe_url}\" style=\"color:#1677e8;text-decoration:none;\">{safe_url}</a></p>"
            )
        }
        None => String::new(),
    };
    let test_html = if test_mode {
        "<p style=\"margin:16px 0 0;padding:10px 14px;border-radius:8px;background-color:#fff7e6;border:1px solid #ffe58f;font-size:12px;line-height:1.7;color:#8c5a00;\">这是一封模板测试邮件，临时密码仅用于展示，请勿用于登录。</p>"
    } else {
        ""
    };
    let content = format!(
        "<p style=\"margin:0 0 14px;\">您好，{}：</p>\
<p style=\"margin:0 0 12px;\">您的 <strong>Model Ferry 模渡</strong>租户门户账号（{}）密码已由管理员重置。</p>\
{}\
<p style=\"margin:0 0 4px;color:#64748b;font-size:13px;\">请使用临时密码登录后立即修改密码；临时密码仅用于本次登录，不能长期使用。</p>\
{portal_html}\
<p style=\"margin:14px 0 0;color:#64748b;font-size:13px;\">如非本人操作，请立即联系管理员。</p>\
{test_html}",
        escape_html(display_name),
        escape_html(email),
        code_box("临时密码", temporary_password)
    );
    EmailTemplate {
        subject,
        plain,
        html: layout("登录密码已重置", &content),
    }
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
    fn verification_code_templates_match_approved_copy_and_html() {
        let template = portal_login_code("123456", 10);
        assert_eq!(template.subject, "【Model Ferry】租户门户登录验证码");
        assert!(template.plain.contains("登录验证码：123456"));
        assert!(template.plain.contains("10 分钟内有效"));
        assert!(template.html.contains("<!DOCTYPE html>"));
        assert!(template.html.contains("Model Ferry"));
        assert!(template.html.contains("模渡"));
        assert!(template.html.contains("cid:mf-logo"));
        assert!(template.html.contains("登录验证码"));
        assert!(template.html.contains("123456"));

        let template = tenant_register_code("owner@acme.test", "654321", 10);
        assert_eq!(template.subject, "【Model Ferry】租户注册邮箱验证码");
        assert!(template.plain.contains("注册邮箱：owner@acme.test"));
        assert!(template.plain.contains("邮箱验证码：654321"));
        assert!(template.html.contains("owner@acme.test"));
        assert!(template.html.contains("654321"));

        let template = member_register_code(
            "Acme",
            "member@acme.test",
            "112233",
            10,
            Some("https://mf-protal.alex.cn/register?token=invite-token"),
        );
        assert_eq!(template.subject, "【Model Ferry】成员邀请注册验证码");
        assert!(template.plain.contains("租户「Acme」"));
        assert!(template.plain.contains("member@acme.test"));
        assert!(template.plain.contains("邮箱验证码：112233"));
        assert!(template
            .plain
            .contains("邀请链接：https://mf-protal.alex.cn/register?token=invite-token"));
        assert!(template.html.contains("Acme"));
        assert!(template.html.contains("member@acme.test"));
        assert!(template
            .html
            .contains("href=\"https://mf-protal.alex.cn/register?token=invite-token\""));
        assert!(template.html.contains("接受邀请并注册"));

        let template = member_register_code("Acme", "member@acme.test", "112233", 10, None);
        assert!(template.plain.contains("请返回邀请页面继续完成注册"));
        assert!(!template.html.contains("接受邀请并注册"));
    }

    #[test]
    fn html_escapes_dynamic_values() {
        let template =
            recharge_rejected("Acme", 10_000, "TR<script>", fixed_time(), "<b>未到账</b>");
        assert!(!template.html.contains("<script>"));
        assert!(!template.html.contains("<b>未到账</b>"));
        assert!(template.html.contains("&lt;script&gt;"));
        assert!(template.html.contains("&lt;b&gt;未到账&lt;/b&gt;"));
    }

    #[test]
    fn recharge_templates_include_order_details_and_beijing_time() {
        let now = fixed_time();
        let template = recharge_pending_admin(
            "Acme",
            "Owner",
            "owner@acme.test",
            100_500_000,
            "TR-001",
            now,
        );
        assert_eq!(template.subject, "【Model Ferry】新的待审核充值申请");
        assert!(template.plain.contains("租户：Acme"));
        assert!(template.plain.contains("申请人：Owner（owner@acme.test）"));
        assert!(template.plain.contains("充值金额：¥100.50"));
        assert!(template.plain.contains("转账流水号：TR-001"));
        assert!(template
            .plain
            .contains("提交时间：2026-12-30 15:05（北京时间）"));
        assert!(template.html.contains("¥100.50"));
        assert!(template.html.contains("TR-001"));

        let template = recharge_approved("Acme", 1_234_560_000, "TR-002", now);
        assert_eq!(template.subject, "【Model Ferry】充值申请已通过");
        assert!(template.plain.contains("充值金额：¥1,234.56"));
        assert!(template
            .plain
            .contains("审核时间：2026-12-30 15:05（北京时间）"));
        assert!(template.html.contains("¥1,234.56"));

        let template = recharge_rejected("Acme", 100_500_000, "TR-003", now, "未到账");
        assert_eq!(template.subject, "【Model Ferry】充值申请未通过");
        assert!(template.plain.contains("驳回原因：未到账"));
        assert!(template.html.contains("驳回原因"));
    }

    #[test]
    fn password_reset_template_includes_temp_password_and_portal_link() {
        let template = password_reset(
            "张三",
            "member@acme.test",
            "TempPass#2026",
            Some("https://mf-protal.alex.cn"),
            false,
        );
        assert_eq!(template.subject, "【Model Ferry】登录密码已重置");
        assert!(template.plain.contains("member@acme.test"));
        assert!(template.plain.contains("临时密码：TempPass#2026"));
        assert!(template
            .plain
            .contains("登录入口：https://mf-protal.alex.cn"));
        assert!(template.html.contains("TempPass#2026"));
        assert!(template.html.contains("前往租户门户登录"));
        assert!(!template.plain.contains("测试邮件"));

        let test_template = password_reset("张三", "member@acme.test", "TempPass#2026", None, true);
        assert!(test_template.subject.ends_with("（测试邮件）"));
        assert!(test_template.plain.contains("模板测试邮件"));
        assert!(test_template.html.contains("模板测试邮件"));
    }

    #[test]
    fn channel_expiry_template_lists_keys_in_plain_and_html() {
        let now = fixed_time();
        let items = [ChannelKeyExpiryItem {
            channel_name: "主渠道",
            label: "default",
            secret_last4: "abcd",
            expires_at: now + chrono::Duration::days(3),
            remaining_days: 3,
        }];
        let template = channel_key_expiry(&items);
        assert_eq!(
            template.subject,
            "【Model Ferry】渠道密钥即将过期提醒（1 个）"
        );
        assert!(template.plain.contains("- 渠道：主渠道"));
        assert!(template.plain.contains("密钥：default（末 4 位：abcd）"));
        assert!(template
            .plain
            .contains("2027-01-02 15:05（北京时间），剩余 3 天"));
        assert!(template.html.contains("主渠道"));
        assert!(template.html.contains("default（末 4 位：abcd）"));
    }
}
