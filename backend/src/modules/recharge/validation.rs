use crate::modules::recharge::dto::AttachmentInput;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;

pub const MIN_ORDER_AMOUNT: i64 = 10_000;
pub const MAX_ORDER_AMOUNT: i64 = 1_000_000_000_000_000;
pub const MAX_ATTACHMENTS: usize = 3;
pub const MAX_ATTACHMENT_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_RECHARGE_BODY_BYTES: usize = 12 * 1024 * 1024;
pub const BODY_LIMIT_MARGIN_BYTES: usize = 64 * 1024;
pub const MAX_TRANSFER_REF_CHARS: usize = 128;
pub const MAX_REMARK_CHARS: usize = 500;
pub const MAX_FILE_NAME_CHARS: usize = 128;
pub const MIN_IDEMPOTENCY_KEY_CHARS: usize = 8;
pub const MAX_IDEMPOTENCY_KEY_CHARS: usize = 128;

pub const STATUS_PENDING: &str = "pending";
pub const STATUS_APPROVED: &str = "approved";
pub const STATUS_REJECTED: &str = "rejected";

const MIME_PNG: &str = "image/png";
const MIME_JPEG: &str = "image/jpeg";
const MIME_WEBP: &str = "image/webp";
const MIME_PDF: &str = "application/pdf";

pub struct DecodedAttachment {
    pub file_name: String,
    pub content_type: String,
    pub content: Vec<u8>,
}

/// 充值金额范围：0.01 元 ~ 10 亿元，单位 micro-CNY（1 元 = 1,000,000 micro）。
pub fn order_amount_is_valid(amount: i64) -> bool {
    (MIN_ORDER_AMOUNT..=MAX_ORDER_AMOUNT).contains(&amount)
}

/// 调账金额：非 0 且绝对值不超过 10 亿元（micro-CNY），注意 i64::MIN 不能取绝对值。
pub fn adjust_amount_is_valid(amount: i64) -> bool {
    amount != 0
        && amount
            .checked_abs()
            .is_some_and(|absolute| absolute <= MAX_ORDER_AMOUNT)
}

pub fn order_status_is_valid(status: &str) -> bool {
    matches!(status, STATUS_PENDING | STATUS_APPROVED | STATUS_REJECTED)
}

pub fn order_is_pending(status: &str) -> bool {
    status == STATUS_PENDING
}

pub fn transfer_ref_is_valid(transfer_ref: &str) -> bool {
    let trimmed = transfer_ref.trim();
    !trimmed.is_empty() && trimmed.chars().count() <= MAX_TRANSFER_REF_CHARS
}

pub fn remark_is_valid(remark: &str) -> bool {
    remark.chars().count() <= MAX_REMARK_CHARS
}

pub fn review_remark_is_valid(review_remark: &str) -> bool {
    let trimmed = review_remark.trim();
    !trimmed.is_empty() && trimmed.chars().count() <= MAX_REMARK_CHARS
}

pub fn reason_is_valid(reason: &str) -> bool {
    review_remark_is_valid(reason)
}

pub fn file_name_is_valid(file_name: &str) -> bool {
    let trimmed = file_name.trim();
    !trimmed.is_empty()
        && trimmed.chars().count() <= MAX_FILE_NAME_CHARS
        && !trimmed.chars().any(char::is_control)
}

pub fn idempotency_key_is_valid(key: &str) -> bool {
    let length = key.chars().count();
    (MIN_IDEMPOTENCY_KEY_CHARS..=MAX_IDEMPOTENCY_KEY_CHARS).contains(&length)
        && !key.chars().any(char::is_whitespace)
        && !key.chars().any(char::is_control)
}

pub fn normalize_content_type(content_type: &str) -> Option<&'static str> {
    match content_type.trim().to_ascii_lowercase().as_str() {
        "png" | MIME_PNG => Some(MIME_PNG),
        "jpeg" | MIME_JPEG => Some(MIME_JPEG),
        "webp" | MIME_WEBP => Some(MIME_WEBP),
        "pdf" | MIME_PDF => Some(MIME_PDF),
        _ => None,
    }
}

pub fn decode_attachments(inputs: &[AttachmentInput]) -> Option<Vec<DecodedAttachment>> {
    if inputs.len() > MAX_ATTACHMENTS {
        return None;
    }
    inputs
        .iter()
        .map(|input| {
            if !file_name_is_valid(&input.file_name) {
                return None;
            }
            let content_type = normalize_content_type(&input.content_type)?;
            let content = STANDARD.decode(input.content_base64.as_bytes()).ok()?;
            if content.len() > MAX_ATTACHMENT_BYTES {
                return None;
            }
            Some(DecodedAttachment {
                file_name: input.file_name.trim().to_owned(),
                content_type: content_type.to_owned(),
                content,
            })
        })
        .collect()
}

pub fn body_limit_sufficient() -> bool {
    let base64_bytes = MAX_ATTACHMENTS * MAX_ATTACHMENT_BYTES.div_ceil(3) * 4;
    MAX_RECHARGE_BODY_BYTES >= base64_bytes + BODY_LIMIT_MARGIN_BYTES
}

pub fn balance_allows(balance: i64, amount: i64) -> bool {
    balance
        .checked_add(amount)
        .is_some_and(|after| amount >= 0 || after >= 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attachment(file_name: &str, content_type: &str, content: &[u8]) -> AttachmentInput {
        AttachmentInput {
            file_name: file_name.to_owned(),
            content_type: content_type.to_owned(),
            content_base64: STANDARD.encode(content),
        }
    }

    #[test]
    fn order_amount_bounds() {
        assert!(order_amount_is_valid(MIN_ORDER_AMOUNT));
        assert!(order_amount_is_valid(100_500_000));
        assert!(order_amount_is_valid(MAX_ORDER_AMOUNT));
        assert!(!order_amount_is_valid(MIN_ORDER_AMOUNT - 1));
        assert!(!order_amount_is_valid(1));
        assert!(!order_amount_is_valid(0));
        assert!(!order_amount_is_valid(-1));
        assert!(!order_amount_is_valid(MAX_ORDER_AMOUNT + 1));

        assert!(!adjust_amount_is_valid(0));
        assert!(adjust_amount_is_valid(-5));
        assert!(adjust_amount_is_valid(MAX_ORDER_AMOUNT));
        assert!(adjust_amount_is_valid(-MAX_ORDER_AMOUNT));
        assert!(!adjust_amount_is_valid(MAX_ORDER_AMOUNT + 1));
        assert!(!adjust_amount_is_valid(-MAX_ORDER_AMOUNT - 1));
        assert!(!adjust_amount_is_valid(i64::MIN));
        assert!(!adjust_amount_is_valid(i64::MAX));
    }

    #[test]
    fn transfer_ref_and_remark_boundaries() {
        assert!(transfer_ref_is_valid("TR-001"));
        assert!(transfer_ref_is_valid(&"a".repeat(MAX_TRANSFER_REF_CHARS)));
        assert!(!transfer_ref_is_valid("   "));
        assert!(!transfer_ref_is_valid(
            &"a".repeat(MAX_TRANSFER_REF_CHARS + 1)
        ));
        assert!(remark_is_valid(""));
        assert!(remark_is_valid(&"备".repeat(MAX_REMARK_CHARS)));
        assert!(!remark_is_valid(&"备".repeat(MAX_REMARK_CHARS + 1)));
        assert!(review_remark_is_valid("未到账"));
        assert!(!review_remark_is_valid(" "));
        assert!(!review_remark_is_valid(&"备".repeat(MAX_REMARK_CHARS + 1)));
        assert!(reason_is_valid("活动赠送"));
        assert!(!reason_is_valid(""));
        assert!(!reason_is_valid(&"理".repeat(MAX_REMARK_CHARS + 1)));
    }

    #[test]
    fn attachment_count_mime_and_file_name_limits() {
        let valid = attachment("proof.png", "image/png", b"png-bytes");
        assert!(decode_attachments(&[valid]).is_some());
        let decoded = decode_attachments(&[attachment("a.PDF", "pdf", b"pdf")]).expect("pdf alias");
        assert_eq!(decoded[0].content_type, MIME_PDF);
        assert_eq!(
            decode_attachments(&[attachment("a.jpg", "image/jpeg", b"j")])
                .expect("jpeg")
                .first()
                .map(|value| value.content_type.as_str()),
            Some(MIME_JPEG)
        );
        assert!(normalize_content_type("image/gif").is_none());
        assert!(normalize_content_type("text/plain").is_none());
        assert!(!file_name_is_valid(""));
        assert!(!file_name_is_valid("   "));
        assert!(!file_name_is_valid(&"a".repeat(MAX_FILE_NAME_CHARS + 1)));
        assert!(!file_name_is_valid("a\u{0007}.png"));

        let four = vec![attachment("a.png", "png", b"a"); MAX_ATTACHMENTS + 1];
        assert!(decode_attachments(&four).is_none());
        let three = vec![attachment("a.png", "png", b"a"); MAX_ATTACHMENTS];
        assert!(decode_attachments(&three).is_some());
        assert!(decode_attachments(&[]).is_some());
    }

    #[test]
    fn attachment_decoding_rejects_invalid_base64_and_oversize() {
        let invalid = AttachmentInput {
            file_name: "a.png".to_owned(),
            content_type: "image/png".to_owned(),
            content_base64: "not-base64!!".to_owned(),
        };
        assert!(decode_attachments(&[invalid]).is_none());

        let oversized = vec![0u8; MAX_ATTACHMENT_BYTES + 1];
        assert!(decode_attachments(&[attachment("big.pdf", "pdf", &oversized)]).is_none());
        let at_limit = vec![0u8; MAX_ATTACHMENT_BYTES];
        assert!(decode_attachments(&[attachment("limit.pdf", "pdf", &at_limit)]).is_some());
    }

    #[test]
    fn order_transitions_are_pending_only() {
        assert!(order_is_pending(STATUS_PENDING));
        assert!(!order_is_pending(STATUS_APPROVED));
        assert!(!order_is_pending(STATUS_REJECTED));
        assert!(order_status_is_valid(STATUS_PENDING));
        assert!(order_status_is_valid(STATUS_APPROVED));
        assert!(order_status_is_valid(STATUS_REJECTED));
        assert!(!order_status_is_valid("paid"));
    }

    #[test]
    fn adjust_idempotency_key_bounds() {
        assert!(idempotency_key_is_valid("adj-0001"));
        assert!(idempotency_key_is_valid(
            &"k".repeat(MAX_IDEMPOTENCY_KEY_CHARS)
        ));
        assert!(!idempotency_key_is_valid("short"));
        assert!(!idempotency_key_is_valid(
            &"k".repeat(MAX_IDEMPOTENCY_KEY_CHARS + 1)
        ));
        assert!(!idempotency_key_is_valid("bad key!!"));
    }

    #[test]
    fn body_limit_covers_max_attachments_after_base64() {
        let base64_bytes = MAX_ATTACHMENTS * MAX_ATTACHMENT_BYTES.div_ceil(3) * 4;
        assert_eq!(base64_bytes, 8_388_612);
        assert!(MAX_RECHARGE_BODY_BYTES >= base64_bytes + BODY_LIMIT_MARGIN_BYTES);
        assert!(body_limit_sufficient());
    }

    #[test]
    fn negative_adjust_cannot_overdraw_balance() {
        assert!(balance_allows(100_000_000, -100_000_000));
        assert!(balance_allows(100_000_000, -20_000_000));
        assert!(!balance_allows(100_000_000, -200_000_000));
        assert!(balance_allows(0, 50_000_000));
        assert!(!balance_allows(1, i64::MIN));
        assert!(!balance_allows(i64::MAX, 1));
    }
}
