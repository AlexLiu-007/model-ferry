//! 配置快照模块：DTO、校验编译、HTTP 客户端与公开类型重导出。

pub mod client;
pub mod compile;
pub mod dto;

pub use client::*;
pub use compile::*;
pub use dto::*;

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use serde_json::{json, Value};

    fn admin_shaped_snapshot() -> Value {
        json!({
            "schema_version": 1,
            "config_revision": 5,
            "fx_revision": 1700000000i64,
            "aliases": [{
                "alias_id": "11111111-1111-1111-1111-111111111111",
                "name": "deepseek-chat",
                "owned_by": "DeepSeek",
                "description": "desc",
                "status": "active",
                "provider_id": "22222222-2222-2222-2222-222222222222",
                "provider_code": "deepseek",
                "provider_name": "DeepSeek",
                "active_version_id": "33333333-3333-3333-3333-333333333333",
                "active_version": "v1",
                "thinking_enabled": true,
                "reasoning_efforts": ["low", "high"],
                "reasoning_effort": "high",
                "input_modalities": ["text"],
                "output_modalities": ["text"],
                "supports_structured_output": false,
                "supports_tools": true,
                "max_context_tokens": 128000,
                "max_output_tokens": 8192,
                "currency": "USD",
                "tier_scheme": {"levels": []},
                "schedule": {},
                "items": [{
                    "item_code": "text_input",
                    "unit": "token",
                    "category": "input",
                    "per_units": 1000000,
                    "prices": {"default": 1000000},
                    "cost_prices": {"default": 500000},
                    "cost_mode": "computed",
                    "cost_mapping": {},
                    "status": "active",
                    "mapping": {
                        "terms": [{"path": ["usage", "prompt_tokens"], "sign": 1}],
                        "scale_num": 1,
                        "scale_den": 1,
                        "clamp_min": 0,
                        "always_missing": false
                    }
                }],
                "routes": [{
                    "route_target_id": "44444444-4444-4444-4444-444444444444",
                    "version_id": "33333333-3333-3333-3333-333333333333",
                    "channel_id": "55555555-5555-5555-5555-555555555555",
                    "upstream_model": "deepseek-chat",
                    "protocols": ["openai_chat"],
                    "priority": 10,
                    "weight": 1
                }],
                "mappings_by_protocol": {
                    "openai_chat": {
                        "text_input": {
                            "sources": [{"paths": ["usage.prompt_tokens"], "sign": 1}]
                        }
                    },
                    "anthropic_messages": {}
                }
            }],
            "providers": [{"id": "22222222-2222-2222-2222-222222222222", "code": "deepseek", "name": "DeepSeek", "status": "active"}],
            "channels": [{
                "id": "55555555-5555-5555-5555-555555555555",
                "name": "chan",
                "base_url": "https://api.deepseek.com",
                "protocol_base_urls": {"openai_chat": "https://api.deepseek.com"},
                "weight": 1,
                "status": "active",
                "auth_type": "bearer",
                "auth_header_name": "Authorization",
                "auth_value_prefix": "Bearer ",
                "extra_headers": [{"name": "x-extra", "value": "1"}]
            }],
            "channel_keys": [{
                "id": "66666666-6666-6666-6666-666666666666",
                "channel_id": "55555555-5555-5555-5555-555555555555",
                "label": "primary",
                "secret_ciphertext": "v1:abc",
                "secret_last4": "1234",
                "status": "active",
                "weight": 1,
                "expires_at": null
            }],
            "virtual_keys": [{
                "id": "77777777-7777-7777-7777-777777777777",
                "tenant_id": "88888888-8888-8888-8888-888888888888",
                "created_by": "99999999-9999-9999-9999-999999999999",
                "assigned_user_id": null,
                "name": "k",
                "key_hash": "0000000000000000000000000000000000000000000000000000000000000000",
                "key_prefix": "sk-mf-abcdef",
                "prefix": "sk-mf-abcdef",
                "status": "active",
                "approval_status": "approved",
                "allowed_models": ["deepseek-chat"],
                "rpm_limit": 10,
                "tpm_limit": null,
                "expires_at": null
            }],
            "tenants": [{"id": "88888888-8888-8888-8888-888888888888", "status": "active"}],
            "users": [{"id": "99999999-9999-9999-9999-999999999999", "tenant_id": "88888888-8888-8888-8888-888888888888", "status": "active"}],
            "billing_items": [{"id": "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb", "code": "text_input", "name": "Text", "unit": "token", "category": "input", "description": "", "status": "active"}],
            "fx": {
                "USD": {
                    "base_currency": "USD",
                    "quote_currency": "CNY",
                    "market_rate": "7.0000000000",
                    "markup_bp": 200,
                    "effective_rate": "7.1400000000",
                    "rate_id": "cccccccc-cccc-cccc-cccc-cccccccccccc",
                    "source": "provider",
                    "fetched_at": "2026-12-27T10:00:00.123456789Z"
                }
            },
            "holidays": {"calendar": ["2026-01-01"]},
            "settings": {"fx_markup": {"default_bp": 200}},
            "snapshot_hash": "deadbeef"
        })
    }

    #[test]
    fn compiles_admin_shaped_snapshot() {
        let value = admin_shaped_snapshot();
        let payload: SnapshotPayload =
            serde_json::from_value(value).expect("deserialize admin shape");
        let snapshot = compile_snapshot(&payload).expect("compile");
        assert_eq!(snapshot.config_revision, 5);
        assert_eq!(snapshot.fx_revision, 1_700_000_000);
        assert_eq!(snapshot.snapshot_hash, "deadbeef");
        let alias = snapshot.aliases.get("deepseek-chat").expect("alias");
        assert!(alias.is_listed());
        assert_eq!(alias.provider_code, "deepseek");
        assert_eq!(alias.input_modalities, vec!["text"]);
        assert_eq!(alias.output_modalities, vec!["text"]);
        assert_eq!(alias.max_context_tokens, Some(128000));
        assert_eq!(alias.max_output_tokens, Some(8192));
        assert_eq!(alias.book.items.len(), 1);
        assert_eq!(alias.routes.len(), 1);
        let channel = snapshot
            .channels
            .get("55555555-5555-5555-5555-555555555555")
            .expect("channel");
        assert_eq!(
            channel.effective_base_url("openai_chat"),
            "https://api.deepseek.com"
        );
        assert_eq!(
            channel.extra_headers,
            vec![("x-extra".to_owned(), "1".to_owned())]
        );
        assert_eq!(channel.keys.len(), 1);
        assert_eq!(snapshot.keys_by_hash.len(), 1);
        assert_eq!(snapshot.tenants.len(), 1);
        let fx_rate = snapshot.fx.get("USD").expect("fx");
        assert_eq!(fx_rate.effective_rate.format_decimal(), "7.1400000000");
        assert!(snapshot
            .holidays
            .contains(NaiveDate::from_ymd_opt(2026, 1, 1).unwrap()));
    }

    #[test]
    fn ignores_legacy_route_transform_and_capabilities_fields() {
        // 旧快照仍可能携带 transform/capabilities；反序列化按 serde 默认忽略未知字段。
        let mut value = admin_shaped_snapshot();
        value["aliases"][0]["routes"][0]["transform"] = json!("canonical");
        value["aliases"][0]["routes"][0]["capabilities"] = json!(["tools", "vision"]);
        let payload: SnapshotPayload =
            serde_json::from_value(value).expect("deserialize legacy route fields");
        let snapshot = compile_snapshot(&payload).expect("compile legacy snapshot");
        let alias = snapshot.aliases.get("deepseek-chat").expect("alias");
        assert_eq!(alias.routes.len(), 1);
        assert_eq!(alias.routes[0].priority, 10);
        assert_eq!(alias.routes[0].weight, 1);
    }

    #[test]
    fn rejects_invalid_snapshot_alias_price_book() {
        let mut value = admin_shaped_snapshot();
        value["aliases"][0]["currency"] = json!("usd");
        let payload: SnapshotPayload = serde_json::from_value(value).expect("deserialize");
        assert!(compile_snapshot(&payload).is_err());
        assert!(serde_json::from_value::<SnapshotPayload>(json!({"schema_version": 2})).is_ok());
    }

    #[test]
    fn rejects_duplicate_alias_name_id_and_key_hash() {
        let mut value = admin_shaped_snapshot();
        let mut duplicate_alias = value["aliases"][0].clone();
        duplicate_alias["alias_id"] = json!("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa");
        value["aliases"]
            .as_array_mut()
            .unwrap()
            .push(duplicate_alias);
        let payload: SnapshotPayload = serde_json::from_value(value).expect("deserialize");
        assert!(compile_snapshot(&payload)
            .unwrap_err()
            .contains("duplicate alias"));

        let mut value = admin_shaped_snapshot();
        let mut duplicate_id = value["aliases"][0].clone();
        duplicate_id["name"] = json!("other-model");
        value["aliases"].as_array_mut().unwrap().push(duplicate_id);
        let payload: SnapshotPayload = serde_json::from_value(value).expect("deserialize");
        assert!(compile_snapshot(&payload)
            .unwrap_err()
            .contains("duplicate alias id"));

        let mut value = admin_shaped_snapshot();
        let mut duplicate_key = value["virtual_keys"][0].clone();
        duplicate_key["id"] = json!("77777777-7777-7777-7777-777777777778");
        value["virtual_keys"]
            .as_array_mut()
            .unwrap()
            .push(duplicate_key);
        let payload: SnapshotPayload = serde_json::from_value(value).expect("deserialize");
        assert!(compile_snapshot(&payload)
            .unwrap_err()
            .contains("duplicate virtual key_hash"));
    }
}
