//! 虚拟 Key 鉴权矩阵（格式 → 哈希查找 → 状态/审批/过期/租户/用户/模型白名单）。

use crate::api::error::ApiError;
use crate::snapshot::{CompiledSnapshot, TenantCfg, VirtualKeyCfg};
use axum::http::{header, HeaderMap};
use chrono::{DateTime, FixedOffset};
use sha2::{Digest, Sha256};

pub const KEY_PREFIX: &str = "sk-mf-";

pub fn hash_key(token: &str) -> [u8; 32] {
    let digest = Sha256::digest(token.as_bytes());
    let mut out = [0u8; 32];
    out.copy_from_slice(digest.as_slice());
    out
}

/// 从 `Authorization: Bearer <token>` 提取 token。
pub fn extract_bearer(headers: &HeaderMap) -> Option<&str> {
    let raw = headers.get(header::AUTHORIZATION)?.to_str().ok()?.trim();
    let (scheme, token) = raw.split_once(' ')?;
    if !scheme.eq_ignore_ascii_case("bearer") {
        return None;
    }
    let token = token.trim();
    if token.is_empty() {
        None
    } else {
        Some(token)
    }
}

/// Anthropic 入口兼容头：`x-api-key: sk-mf-...`。
pub fn extract_x_api_key(headers: &HeaderMap) -> Option<&str> {
    headers
        .get("x-api-key")?
        .to_str()
        .ok()
        .map(str::trim)
        .filter(|token| !token.is_empty())
}

/// 按入口协议提取 Key token：`anthropic_messages` 优先 `x-api-key`、`gemini_generate_content`
/// 优先 `x-goog-api-key`（均兼容 Bearer）；其余仅 Bearer。
pub fn extract_entry_token<'a>(headers: &'a HeaderMap, entry_protocol: &str) -> Option<&'a str> {
    if entry_protocol == "anthropic_messages" {
        if let Some(token) = extract_x_api_key(headers) {
            return Some(token);
        }
    }
    if entry_protocol == "gemini_generate_content" {
        if let Some(token) = headers
            .get("x-goog-api-key")
            .and_then(|value| value.to_str().ok())
            .map(str::trim)
            .filter(|token| !token.is_empty())
        {
            return Some(token);
        }
    }
    extract_bearer(headers)
}

/// 仅按 Key 状态鉴权（不校验模型白名单）。
pub fn authenticate_key<'a>(
    snapshot: &'a CompiledSnapshot,
    headers: &HeaderMap,
    now: DateTime<FixedOffset>,
) -> Result<(&'a VirtualKeyCfg, &'a TenantCfg), ApiError> {
    authenticate_key_for_protocol(snapshot, headers, now, "openai_chat")
}

/// 通用 Key 提取（`/v1/models` 等兼容端点）：Bearer → `x-api-key` → `x-goog-api-key` → `?key=`。
pub fn extract_any_key<'a>(headers: &'a HeaderMap, query_key: Option<&'a str>) -> Option<&'a str> {
    if let Some(token) = extract_bearer(headers) {
        return Some(token);
    }
    if let Some(token) = extract_x_api_key(headers) {
        return Some(token);
    }
    if let Some(token) = headers
        .get("x-goog-api-key")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|token| !token.is_empty())
    {
        return Some(token);
    }
    query_key.map(str::trim).filter(|token| !token.is_empty())
}

/// 按入口协议提取 Key 并鉴权（Anthropic 支持 `x-api-key` / `Authorization: Bearer`）。
pub fn authenticate_key_for_protocol<'a>(
    snapshot: &'a CompiledSnapshot,
    headers: &HeaderMap,
    now: DateTime<FixedOffset>,
    entry_protocol: &str,
) -> Result<(&'a VirtualKeyCfg, &'a TenantCfg), ApiError> {
    let token =
        extract_entry_token(headers, entry_protocol).ok_or_else(ApiError::invalid_api_key)?;
    authenticate_token(snapshot, token, now)
}

/// 兼容端点多 Key 来源：Bearer / x-api-key / x-goog-api-key / ?key=。
pub fn authenticate_key_flexible<'a>(
    snapshot: &'a CompiledSnapshot,
    headers: &HeaderMap,
    query_key: Option<&str>,
    now: DateTime<FixedOffset>,
) -> Result<(&'a VirtualKeyCfg, &'a TenantCfg), ApiError> {
    let token = extract_any_key(headers, query_key).ok_or_else(ApiError::invalid_api_key)?;
    authenticate_token(snapshot, token, now)
}

pub fn authenticate_token<'a>(
    snapshot: &'a CompiledSnapshot,
    token: &str,
    now: DateTime<FixedOffset>,
) -> Result<(&'a VirtualKeyCfg, &'a TenantCfg), ApiError> {
    if !token.starts_with(KEY_PREFIX) {
        return Err(ApiError::invalid_api_key());
    }
    let hash = hash_key(token);
    let key = snapshot
        .keys_by_hash
        .get(&hash)
        .ok_or_else(ApiError::invalid_api_key)?;
    check_key_state(snapshot, key, now)?;
    let tenant = snapshot
        .tenants
        .get(&key.tenant_id)
        .filter(|tenant| tenant.status == "active")
        .ok_or_else(|| {
            ApiError::forbidden(
                "tenant_disabled",
                "The tenant associated with this API key is disabled.",
            )
        })?;
    Ok((key, tenant))
}

pub fn check_key_state(
    snapshot: &CompiledSnapshot,
    key: &VirtualKeyCfg,
    now: DateTime<FixedOffset>,
) -> Result<(), ApiError> {
    if key.status != "active" {
        return Err(ApiError::forbidden(
            "key_disabled",
            "This API key has been disabled.",
        ));
    }
    match key.approval_status.as_str() {
        "approved" => {}
        "pending" => {
            return Err(ApiError::forbidden(
                "key_pending_approval",
                "This API key is pending approval.",
            ))
        }
        "rejected" => {
            return Err(ApiError::forbidden(
                "key_rejected",
                "This API key has been rejected.",
            ))
        }
        _ => {
            return Err(ApiError::forbidden(
                "key_rejected",
                "This API key is not approved.",
            ))
        }
    }
    if let Some(expires_at) = key.expires_at {
        if expires_at <= now {
            return Err(ApiError::forbidden(
                "key_expired",
                "This API key has expired.",
            ));
        }
    }
    if let Some(tenant) = snapshot.tenants.get(&key.tenant_id) {
        if tenant.status != "active" {
            return Err(ApiError::forbidden(
                "tenant_disabled",
                "The tenant associated with this API key is disabled.",
            ));
        }
    } else {
        return Err(ApiError::forbidden(
            "tenant_disabled",
            "The tenant associated with this API key is disabled.",
        ));
    }
    if let Some(user) = snapshot.users.get(&key.created_by) {
        if user.status != "active" {
            return Err(ApiError::forbidden(
                "user_disabled",
                "The user who created this API key is disabled.",
            ));
        }
    } else {
        return Err(ApiError::forbidden(
            "user_disabled",
            "The user who created this API key is not active.",
        ));
    }
    if let Some(assigned) = &key.assigned_user_id {
        let active = snapshot
            .users
            .get(assigned)
            .map(|user| user.status == "active")
            .unwrap_or(false);
        if !active {
            return Err(ApiError::forbidden(
                "user_disabled",
                "The user assigned to this API key is disabled.",
            ));
        }
    }
    Ok(())
}

/// 模型白名单：空数组 = 拒绝所有模型（REQ-031）；非空必须包含（大小写不敏感）。
pub fn key_allows_model(key: &VirtualKeyCfg, model: &str) -> bool {
    key.allowed_models
        .iter()
        .any(|allowed| allowed.eq_ignore_ascii_case(model))
}

pub fn check_model_allowed(key: &VirtualKeyCfg, model: &str) -> Result<(), ApiError> {
    if !key_allows_model(key, model) {
        return Err(ApiError::forbidden(
            "model_not_allowed",
            "This API key is not allowed to access the requested model.",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::{compile_snapshot, SnapshotPayload};
    use serde_json::json;

    fn snapshot_with_keys(keys: Vec<serde_json::Value>) -> CompiledSnapshot {
        let payload: SnapshotPayload = serde_json::from_value(json!({
            "schema_version": 1,
            "config_revision": 1,
            "fx_revision": 0,
            "snapshot_hash": "hash",
            "aliases": [],
            "providers": [],
            "channels": [{"id": "ch1", "name": "c1", "base_url": "http://localhost", "status": "active"}],
            "channel_keys": [],
            "virtual_keys": keys,
            "tenants": [{"id": "t1", "status": "active"}],
            "users": [
                {"id": "u1", "status": "active"},
                {"id": "u2", "status": "active"},
                {"id": "u-disabled", "status": "disabled"}
            ],
            "fx": {},
            "holidays": {},
            "settings": {}
        }))
        .expect("payload");
        compile_snapshot(&payload).expect("compile snapshot")
    }

    fn key_json(token: &str, overrides: serde_json::Value) -> serde_json::Value {
        let hash: String = hash_key(token).iter().map(|b| format!("{b:02x}")).collect();
        let mut base = json!({
            "id": "k1",
            "tenant_id": "t1",
            "created_by": "u1",
            "assigned_user_id": null,
            "name": "key",
            "key_hash": hash,
            "key_prefix": &token[..12.min(token.len())],
            "status": "active",
            "approval_status": "approved",
            "allowed_models": ["gpt-4o"],
            "rpm_limit": null,
            "tpm_limit": null,
            "expires_at": null
        });
        if let (Some(base_obj), Some(over_obj)) = (base.as_object_mut(), overrides.as_object()) {
            for (k, v) in over_obj {
                base_obj.insert(k.clone(), v.clone());
            }
        }
        base
    }

    fn headers(token: &str) -> HeaderMap {
        let mut map = HeaderMap::new();
        map.insert(
            header::AUTHORIZATION,
            format!("Bearer {token}").parse().unwrap(),
        );
        map
    }

    fn now() -> DateTime<FixedOffset> {
        DateTime::parse_from_rfc3339("2026-12-27T12:00:00+08:00").unwrap()
    }

    const TOKEN: &str = "sk-mf-abcdef1234567890";

    #[test]
    fn auth_matrix_rejects_invalid_and_disabled() {
        let snap = snapshot_with_keys(vec![
            key_json(TOKEN, json!({})),
            key_json(
                "sk-mf-disabled-000000000",
                json!({"id": "k2", "status": "disabled"}),
            ),
            key_json(
                "sk-mf-pending-0000000000",
                json!({"id": "k3", "approval_status": "pending"}),
            ),
            key_json(
                "sk-mf-rejected-000000000",
                json!({"id": "k4", "approval_status": "rejected"}),
            ),
            key_json(
                "sk-mf-expired-0000000000",
                json!({"id": "k5", "expires_at": "2026-01-01T00:00:00Z"}),
            ),
            key_json(
                "sk-mf-tenant-0000000000",
                json!({"id": "k6", "tenant_id": "t-off"}),
            ),
            key_json(
                "sk-mf-creator-000000000",
                json!({"id": "k7", "created_by": "u-disabled"}),
            ),
            key_json(
                "sk-mf-assign-0000000000",
                json!({"id": "k8", "assigned_user_id": "u-disabled"}),
            ),
        ]);
        // 无/错 Authorization
        assert_eq!(
            authenticate_key(&snap, &HeaderMap::new(), now())
                .unwrap_err()
                .status
                .as_u16(),
            401
        );
        let mut wrong = HeaderMap::new();
        wrong.insert(
            header::AUTHORIZATION,
            "Bearer sk-mf-not-found-000000".parse().unwrap(),
        );
        assert_eq!(
            authenticate_key(&snap, &wrong, now()).unwrap_err().code,
            "invalid_api_key"
        );
        let mut bad_scheme = HeaderMap::new();
        bad_scheme.insert(header::AUTHORIZATION, "Basic abc".parse().unwrap());
        assert_eq!(
            authenticate_key(&snap, &bad_scheme, now())
                .unwrap_err()
                .status
                .as_u16(),
            401
        );

        let (key, _tenant) = authenticate_key(&snap, &headers(TOKEN), now()).expect("valid key");
        assert_eq!(key.id, "k1");
        assert!(check_model_allowed(key, "gpt-4o").is_ok());
        assert_eq!(
            check_model_allowed(key, "other-model").unwrap_err().code,
            "model_not_allowed"
        );

        let cases = [
            ("sk-mf-disabled-000000000", "key_disabled"),
            ("sk-mf-pending-0000000000", "key_pending_approval"),
            ("sk-mf-rejected-000000000", "key_rejected"),
            ("sk-mf-expired-0000000000", "key_expired"),
            ("sk-mf-tenant-0000000000", "tenant_disabled"),
            ("sk-mf-creator-000000000", "user_disabled"),
            ("sk-mf-assign-0000000000", "user_disabled"),
        ];
        for (token, expected_code) in cases {
            let err = authenticate_key(&snap, &headers(token), now()).unwrap_err();
            assert_eq!(err.status.as_u16(), 403, "{token}");
            assert_eq!(err.code, expected_code, "{token}");
        }
    }

    #[test]
    fn gemini_entry_token_prefers_x_goog_api_key_and_falls_back_to_bearer() {
        let mut map = HeaderMap::new();
        map.insert("x-goog-api-key", "sk-mf-gemini-000000".parse().unwrap());
        assert_eq!(
            extract_entry_token(&map, "gemini_generate_content"),
            Some("sk-mf-gemini-000000")
        );
        assert_eq!(extract_entry_token(&map, "openai_chat"), None);
        let bearer = headers(TOKEN);
        assert_eq!(
            extract_entry_token(&bearer, "gemini_generate_content"),
            Some(TOKEN)
        );
        let mut both = bearer;
        both.insert("x-goog-api-key", "sk-mf-header-000000".parse().unwrap());
        assert_eq!(
            extract_entry_token(&both, "gemini_generate_content"),
            Some("sk-mf-header-000000")
        );
    }

    #[test]
    fn empty_allowed_models_denies_all() {
        let snap = snapshot_with_keys(vec![key_json(TOKEN, json!({"allowed_models": []}))]);
        let (key, _) = authenticate_key(&snap, &headers(TOKEN), now()).unwrap();
        assert!(!key_allows_model(key, "gpt-4o"));
        assert_eq!(
            check_model_allowed(key, "gpt-4o").unwrap_err().code,
            "model_not_allowed"
        );
    }

    #[test]
    fn allowed_models_match_case_insensitively() {
        let snap = snapshot_with_keys(vec![key_json(TOKEN, json!({"allowed_models": ["GPT-4o"]}))]);
        let (key, _) = authenticate_key(&snap, &headers(TOKEN), now()).unwrap();
        assert!(key_allows_model(key, "gpt-4o"));
    }

    #[test]
    fn key_hash_accepts_base64_encoding() {
        use base64::Engine;
        let raw = hash_key(TOKEN);
        let b64 = base64::engine::general_purpose::STANDARD.encode(raw);
        let snap = snapshot_with_keys(vec![key_json(TOKEN, json!({"key_hash": b64}))]);
        assert!(authenticate_key(&snap, &headers(TOKEN), now()).is_ok());
    }

    #[test]
    fn extract_any_key_supports_models_compat_sources() {
        let mut map = HeaderMap::new();
        assert_eq!(extract_any_key(&map, Some("sk-query")), Some("sk-query"));
        map.insert("x-goog-api-key", "sk-goog".parse().unwrap());
        assert_eq!(extract_any_key(&map, Some("sk-query")), Some("sk-goog"));
        map.insert("x-api-key", "sk-anthropic".parse().unwrap());
        assert_eq!(
            extract_any_key(&map, Some("sk-query")),
            Some("sk-anthropic")
        );
        map.insert(header::AUTHORIZATION, "Bearer sk-bearer".parse().unwrap());
        assert_eq!(extract_any_key(&map, Some("sk-query")), Some("sk-bearer"));
    }
}
