//! 路由与准入控制：alias 路由按 priority 升序、同 priority 权重随机；过滤渠道/密钥可用性；RPM/TPM 限流。

pub mod cooldown;
pub mod ratelimit;

pub use cooldown::CooldownTracker;

use crate::api::error::ApiError;
use crate::infra::crypto::decrypt_secret;
use crate::snapshot::{ChannelCfg, ChannelKeyCfg, CompiledAlias, CompiledSnapshot, RouteTarget};
use chrono::{DateTime, FixedOffset};
use rand::Rng;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Mutex;

pub const ENTRY_PROTOCOL: &str = "openai_chat";
/// 已实现的上游协议适配器（与 `mf-proto` 对齐）。
pub const IMPLEMENTED_UPSTREAM_PROTOCOLS: [&str; 4] = [
    "openai_chat",
    "openai_responses",
    "anthropic_messages",
    "gemini_generate_content",
];

/// 路由变换方式由入口协议与路由声明的上游协议自动推导（REQ-052）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouteTransform {
    /// 入口协议在路由 `protocols` 中：请求/响应原样透传。
    Passthrough,
    /// 入口协议不在路由 `protocols` 中：选择首个已实现的上游协议做协议翻译。
    Canonical { upstream_protocol: &'static str },
}

impl RouteTransform {
    /// 该变换实际使用的上游协议（透传 = 入口协议；翻译 = 选中的上游协议）。
    pub fn upstream_protocol<'a>(&'a self, entry_protocol: &'a str) -> &'a str {
        match self {
            RouteTransform::Passthrough => entry_protocol,
            RouteTransform::Canonical { upstream_protocol } => upstream_protocol,
        }
    }
}

fn implemented_protocol(protocol: &str) -> Option<&'static str> {
    IMPLEMENTED_UPSTREAM_PROTOCOLS
        .iter()
        .copied()
        .find(|implemented| *implemented == protocol)
}

/// 入口不在 `protocols` 时优先取 `normalize_targets[entry_protocol]` 配置的目标上游协议
/// （须在 `protocols` 中且已实现）；否则按 `route.protocols` 顺序选首个已实现上游协议。
fn configured_normalize_target(
    route: &RouteTarget,
    protocols: &[String],
    entry_protocol: &str,
) -> Option<&'static str> {
    route
        .normalize_targets
        .get(entry_protocol)
        .filter(|target| protocols.iter().any(|protocol| protocol == *target))
        .and_then(|target| implemented_protocol(target))
}

/// 按「入口协议 ∈ route.protocols → passthrough；否则优先归一化配置目标，再选首个已实现上游协议」
/// 推导变换方式；无可用上游协议时返回 `None`（该路由会被跳过）。
pub fn resolve_route_transform(
    route: &RouteTarget,
    entry_protocol: &str,
) -> Option<RouteTransform> {
    let protocols = route.effective_protocols();
    if protocols.iter().any(|protocol| protocol == entry_protocol) {
        return Some(RouteTransform::Passthrough);
    }
    if let Some(upstream_protocol) = configured_normalize_target(route, &protocols, entry_protocol)
    {
        return Some(RouteTransform::Canonical { upstream_protocol });
    }
    protocols
        .iter()
        .find_map(|protocol| implemented_protocol(protocol))
        .map(|upstream_protocol| RouteTransform::Canonical { upstream_protocol })
}

/// 能力感知协议选择（ADR-008 §2.1 / REQ-059）：入口在 `protocols` 中走 passthrough；否则
/// 若 `normalize_targets[entry_protocol]` 显式配置了目标协议（须在 `protocols` 中且已实现），
/// 始终使用该目标协议（不再因 `check_request` 失败静默回退到其他协议；不支持的字段由管线
/// 按 `unsupported_capability` 返回 400 并记录配置的目标协议）。未配置目标时按
/// `route.protocols` 顺序选首个通过 `check_request` 的已实现协议做 canonical 翻译；全部不满足
/// 时保留首个已实现协议作为回退（由管线返回 `unsupported_capability`）；路由不含任何已实现
/// 协议时返回 `None`（跳过该路由）。
pub fn resolve_route_transform_for_request(
    route: &RouteTarget,
    entry_protocol: &str,
    request: &mf_proto::ir::ChatRequest,
) -> Option<RouteTransform> {
    let protocols = route.effective_protocols();
    if protocols.iter().any(|protocol| protocol == entry_protocol) {
        return Some(RouteTransform::Passthrough);
    }
    if let Some(upstream_protocol) = configured_normalize_target(route, &protocols, entry_protocol)
    {
        return Some(RouteTransform::Canonical { upstream_protocol });
    }
    let mut fallback: Option<&'static str> = None;
    for protocol in &protocols {
        let Some(implemented) = implemented_protocol(protocol) else {
            continue;
        };
        if fallback.is_none() {
            fallback = Some(implemented);
        }
        if mf_proto::capabilities::check_request(request, entry_protocol, implemented).is_ok() {
            return Some(RouteTransform::Canonical {
                upstream_protocol: implemented,
            });
        }
    }
    fallback.map(|upstream_protocol| RouteTransform::Canonical { upstream_protocol })
}

pub struct RouteCandidate<'a> {
    pub route: &'a RouteTarget,
    pub channel: &'a ChannelCfg,
    pub transform: RouteTransform,
}

/// 租户专属折扣规则中带有渠道/上游 Key 作用域的规则同时充当路由绑定：
/// 仅允许 `tenant + model` 对应的渠道，若指定 Key 则仅允许该 Key。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TenantRouteBinding {
    channels: BTreeMap<String, Option<BTreeSet<String>>>,
}

impl TenantRouteBinding {
    pub fn is_restricted(&self) -> bool {
        !self.channels.is_empty()
    }

    pub fn insert_rule(&mut self, channel_id: &str, channel_key_id: Option<&str>) {
        let channel_id = channel_id.trim();
        if channel_id.is_empty() {
            return;
        }
        match channel_key_id
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            None => {
                self.channels.insert(channel_id.to_owned(), None);
            }
            Some(key_id) => {
                let entry = self
                    .channels
                    .entry(channel_id.to_owned())
                    .or_insert_with(|| Some(BTreeSet::new()));
                if let Some(keys) = entry {
                    keys.insert(key_id.to_owned());
                }
            }
        }
    }

    pub fn allows_channel(&self, channel_id: &str) -> bool {
        !self.is_restricted() || self.channels.contains_key(channel_id)
    }

    pub fn channel_key_ids(&self, channel_id: &str) -> Option<&BTreeSet<String>> {
        if self.channels.is_empty() {
            return None;
        }
        self.channels
            .get(channel_id)
            .and_then(|entry| entry.as_ref())
    }
}

pub fn tenant_route_binding(
    snapshot: &CompiledSnapshot,
    tenant_id: &str,
    alias_id: &str,
) -> TenantRouteBinding {
    let mut binding = TenantRouteBinding::default();
    if let Some(rules) = snapshot.tenant_discounts.get(tenant_id) {
        for rule in rules {
            if rule.alias_id != alias_id {
                continue;
            }
            let Some(channel_id) = rule
                .channel_id
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
            else {
                continue;
            };
            binding.insert_rule(channel_id, rule.channel_key_id.as_deref());
        }
    }
    binding
}

/// 同优先级内按权重随机无放回排序；weight <= 0 跳过。
pub fn weighted_order<T: Copy>(
    items: &[T],
    weight_of: impl Fn(T) -> i64,
    rng: &mut impl Rng,
) -> Vec<T> {
    let mut remaining: Vec<(T, i64)> = items
        .iter()
        .copied()
        .filter_map(|item| {
            let weight = weight_of(item);
            (weight > 0).then_some((item, weight))
        })
        .collect();
    let mut ordered = Vec::with_capacity(remaining.len());
    while !remaining.is_empty() {
        let total: i64 = remaining.iter().map(|(_, weight)| *weight).sum();
        let mut pick = rng.gen_range(0..total);
        let mut selected = 0usize;
        for (index, (_, weight)) in remaining.iter().enumerate() {
            if pick < *weight {
                selected = index;
                break;
            }
            pick -= *weight;
        }
        let (item, _) = remaining.remove(selected);
        ordered.push(item);
    }
    ordered
}

pub fn select_channel_key<'a>(
    channel: &'a ChannelCfg,
    now: DateTime<FixedOffset>,
    rng: &mut impl Rng,
) -> Option<&'a ChannelKeyCfg> {
    select_channel_key_with_binding(channel, None, now, rng)
}

pub fn select_channel_key_with_binding<'a>(
    channel: &'a ChannelCfg,
    allowed_key_ids: Option<&BTreeSet<String>>,
    now: DateTime<FixedOffset>,
    rng: &mut impl Rng,
) -> Option<&'a ChannelKeyCfg> {
    let usable: Vec<&ChannelKeyCfg> = channel
        .keys
        .iter()
        .filter(|key| {
            key.is_usable(now) && allowed_key_ids.map_or(true, |ids| ids.contains(&key.id))
        })
        .collect();
    weighted_order(&usable, |key| key.weight as i64, rng)
        .into_iter()
        .next()
}

/// 按权重顺序返回渠道内所有可用 Key；冷却中的 Key 仅在全部 Key 都冷却时兜底。
pub fn ordered_channel_keys_with_binding<'a>(
    channel: &'a ChannelCfg,
    allowed_key_ids: Option<&BTreeSet<String>>,
    now: DateTime<FixedOffset>,
    rng: &mut impl Rng,
    cooldown: &CooldownTracker,
    at: std::time::Instant,
) -> Vec<&'a ChannelKeyCfg> {
    let usable: Vec<&ChannelKeyCfg> = channel
        .keys
        .iter()
        .filter(|key| {
            key.is_usable(now) && allowed_key_ids.map_or(true, |ids| ids.contains(&key.id))
        })
        .collect();
    let ordered = weighted_order(&usable, |key| key.weight as i64, rng);
    let (ready, cooling): (Vec<&ChannelKeyCfg>, Vec<&ChannelKeyCfg>) = ordered
        .into_iter()
        .partition(|key| !cooldown.is_cooling(&format!("key:{}", key.id), at));
    if ready.is_empty() {
        cooling
    } else {
        ready
    }
}

/// 过滤冷却中的渠道；若所有候选渠道都在冷却，则保留全部作为兜底。
pub fn prefer_non_cooling_channels<'a, 'b>(
    candidates: Vec<RouteCandidate<'a>>,
    cooldown: &CooldownTracker,
    at: std::time::Instant,
) -> Vec<RouteCandidate<'a>> {
    if cooldown.disabled() {
        return candidates;
    }
    let ready: Vec<bool> = candidates
        .iter()
        .map(|candidate| !cooldown.is_cooling(&format!("channel:{}", candidate.channel.id), at))
        .collect();
    if ready.iter().any(|is_ready| !is_ready) && ready.iter().any(|is_ready| *is_ready) {
        candidates
            .into_iter()
            .zip(ready)
            .filter_map(|(candidate, is_ready)| is_ready.then_some(candidate))
            .collect()
    } else {
        candidates
    }
}

pub fn route_supports_entry(route: &RouteTarget, entry_protocol: &str) -> bool {
    resolve_route_transform(route, entry_protocol).is_some()
}

/// 构造候选路由列表（已按 priority + 权重随机排序、过滤不可用渠道/密钥/协议）。
pub fn build_candidates<'a>(
    snapshot: &'a CompiledSnapshot,
    alias: &'a CompiledAlias,
    entry_protocol: &str,
    request: &mf_proto::ir::ChatRequest,
    now: DateTime<FixedOffset>,
    rng: &mut impl Rng,
) -> Result<Vec<RouteCandidate<'a>>, ApiError> {
    build_candidates_with_binding(
        snapshot,
        alias,
        entry_protocol,
        request,
        now,
        rng,
        &TenantRouteBinding::default(),
    )
}

#[allow(clippy::too_many_arguments)]
pub fn build_candidates_with_binding<'a>(
    snapshot: &'a CompiledSnapshot,
    alias: &'a CompiledAlias,
    entry_protocol: &str,
    request: &mf_proto::ir::ChatRequest,
    now: DateTime<FixedOffset>,
    rng: &mut impl Rng,
    binding: &TenantRouteBinding,
) -> Result<Vec<RouteCandidate<'a>>, ApiError> {
    if alias.status != "active" || alias.routes.is_empty() {
        return Err(ApiError::new(
            axum::http::StatusCode::NOT_FOUND,
            "model_not_found",
            "The model does not exist.",
        ));
    }
    let active_routes: Vec<&RouteTarget> = alias
        .routes
        .iter()
        .filter(|route| {
            route.version_id.is_none()
                || alias.active_version_id.is_none()
                || route.version_id == alias.active_version_id
        })
        .collect();
    if active_routes.is_empty() {
        return Err(ApiError::new(
            axum::http::StatusCode::NOT_FOUND,
            "model_not_found",
            "The model does not exist.",
        ));
    }
    if !active_routes
        .iter()
        .any(|route| route_supports_entry(route, entry_protocol) && route.weight > 0)
    {
        return Err(ApiError::new(
            axum::http::StatusCode::NOT_IMPLEMENTED,
            "protocol_not_supported",
            "No route supports the requested protocol.",
        ));
    }

    let mut by_priority: BTreeMap<i32, Vec<&RouteTarget>> = BTreeMap::new();
    for route in active_routes {
        if route.weight <= 0 || !route_supports_entry(route, entry_protocol) {
            continue;
        }
        if !binding.allows_channel(&route.channel_id) {
            continue;
        }
        let allowed_key_ids = binding.channel_key_ids(&route.channel_id);
        let channel_usable = snapshot
            .channels
            .get(&route.channel_id)
            .map(|channel| {
                channel.is_active()
                    && channel.keys.iter().any(|key| {
                        key.is_usable(now)
                            && allowed_key_ids.map_or(true, |ids| ids.contains(&key.id))
                    })
            })
            .unwrap_or(false);
        if !channel_usable {
            continue;
        }
        by_priority.entry(route.priority).or_default().push(route);
    }

    let mut candidates = Vec::new();
    for routes in by_priority.values() {
        let ordered = weighted_order(routes, |route| route.weight as i64, rng);
        for route in ordered {
            if let (Some(channel), Some(transform)) = (
                snapshot.channels.get(&route.channel_id),
                resolve_route_transform_for_request(route, entry_protocol, request),
            ) {
                candidates.push(RouteCandidate {
                    route,
                    channel,
                    transform,
                });
            }
        }
    }
    if candidates.is_empty() {
        return Err(ApiError::unavailable(
            "no_available_channel",
            if binding.is_restricted() {
                "No available channel for the configured tenant route."
            } else {
                "No available channel for the requested model."
            },
        ));
    }
    Ok(candidates)
}

/// 上游密钥内存缓存（按 channel_key id 缓存明文；不落日志）。
/// 渠道密钥明文缓存上限；达到上限时整体清空轮换，避免无限增长。
pub const MAX_SECRET_CACHE_ENTRIES: usize = 1024;

#[derive(Default)]
pub struct SecretCache {
    inner: Mutex<HashMap<String, String>>,
}

impl SecretCache {
    pub fn decrypt(
        &self,
        channel_key: &ChannelKeyCfg,
        secret_key: &[u8; 32],
    ) -> Result<String, String> {
        let cache_key = format!("{}:{}", channel_key.id, channel_key.secret_ciphertext);
        if let Ok(guard) = self.inner.lock() {
            if let Some(cached) = guard.get(&cache_key) {
                return Ok(cached.clone());
            }
        }
        let plaintext = decrypt_secret(secret_key, &channel_key.secret_ciphertext)
            .map_err(|err| err.to_string())?;
        if let Ok(mut guard) = self.inner.lock() {
            if guard.len() >= MAX_SECRET_CACHE_ENTRIES && !guard.contains_key(&cache_key) {
                guard.clear();
            }
            guard.insert(cache_key, plaintext.clone());
        }
        Ok(plaintext)
    }

    pub fn len(&self) -> usize {
        self.inner.lock().map(|guard| guard.len()).unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// 构造上游认证头与额外头（不记录日志）。
/// `service_account_token` 仅在 `auth_type == "service_account"` 时使用（已换取并缓存的 access token）。
pub fn build_upstream_headers(
    channel: &ChannelCfg,
    secret: Option<&str>,
    service_account_token: Option<&str>,
) -> Vec<(String, String)> {
    let mut headers = Vec::new();
    match channel.auth_type.as_str() {
        "none" => {}
        "service_account" => {
            if let Some(token) = service_account_token {
                let name = if channel.auth_header_name.trim().is_empty() {
                    "Authorization".to_owned()
                } else {
                    channel.auth_header_name.trim().to_owned()
                };
                let prefix = if channel.auth_value_prefix.is_empty()
                    && (channel.auth_header_name.trim().is_empty()
                        || name.eq_ignore_ascii_case("Authorization"))
                {
                    "Bearer ".to_owned()
                } else {
                    channel.auth_value_prefix.clone()
                };
                headers.push((name, format!("{prefix}{token}")));
            }
        }
        "bearer" | "api_key_header" => {
            if let Some(secret) = secret {
                let name = if channel.auth_header_name.trim().is_empty() {
                    "Authorization".to_owned()
                } else {
                    channel.auth_header_name.trim().to_owned()
                };
                let prefix = if channel.auth_type == "bearer"
                    && channel.auth_header_name.trim().is_empty()
                    && channel.auth_value_prefix.is_empty()
                {
                    "Bearer ".to_owned()
                } else {
                    channel.auth_value_prefix.clone()
                };
                headers.push((name, format!("{prefix}{secret}")));
            }
        }
        "query" => {}
        _ => {
            if let Some(secret) = secret {
                headers.push((
                    channel.auth_header_name.clone(),
                    format!("{}{}", channel.auth_value_prefix, secret),
                ));
            }
        }
    }
    for (name, value) in &channel.extra_headers {
        headers.push((name.clone(), value.clone()));
    }
    headers
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::rngs::StdRng;
    use rand::SeedableRng;

    #[test]
    fn weighted_order_respects_priority_groups_and_weights() {
        let items = vec![("a", 0i64), ("b", 1), ("c", 3)];
        let mut rng = StdRng::seed_from_u64(42);
        let ordered = weighted_order(&items, |item| item.1, &mut rng);
        assert_eq!(ordered.len(), 2, "zero weight skipped");
        assert!(!ordered.iter().any(|(name, _)| *name == "a"));
        assert_eq!(
            ordered
                .iter()
                .map(|(n, _)| *n)
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            2
        );
    }

    #[test]
    fn weighted_order_is_biased_by_weight() {
        let items = vec![("heavy", 9i64), ("light", 1)];
        let mut rng = StdRng::seed_from_u64(7);
        let mut heavy_first = 0;
        for _ in 0..1000 {
            let ordered = weighted_order(&items, |item| item.1, &mut rng);
            if ordered[0].0 == "heavy" {
                heavy_first += 1;
            }
        }
        assert!(
            heavy_first > 800 && heavy_first < 980,
            "heavy_first={heavy_first}"
        );
    }

    #[test]
    fn weighted_order_skips_non_positive_weights() {
        let items = vec![(1, 0i64), (2, -5), (3, 0)];
        let mut rng = StdRng::seed_from_u64(1);
        assert!(weighted_order(&items, |item| item.1, &mut rng).is_empty());
    }

    #[test]
    fn service_account_headers_use_access_token_not_channel_secret() {
        let channel = ChannelCfg {
            id: "ch".to_owned(),
            name: "vertex".to_owned(),
            base_url:
                "https://us-central1-aiplatform.googleapis.com/v1/projects/p/locations/us-central1"
                    .to_owned(),
            protocol_base_urls: BTreeMap::new(),
            cost_discount_bp: 10_000,
            status: "active".to_owned(),
            auth_type: "service_account".to_owned(),
            auth_header_name: "Authorization".to_owned(),
            auth_value_prefix: "Bearer ".to_owned(),
            auth_query_name: String::new(),
            extra_headers: vec![("x-custom".to_owned(), "1".to_owned())],
            extra_query: Vec::new(),
            service_account_email: String::new(),
            service_account_token_uri: String::new(),
            service_account_scope: String::new(),
            keys: Vec::new(),
        };
        let headers = build_upstream_headers(
            &channel,
            Some("{\"private_key\":\"secret\"}"),
            Some("access-token"),
        );
        assert!(headers.contains(&("Authorization".to_owned(), "Bearer access-token".to_owned())));
        assert!(!headers
            .iter()
            .any(|(_, value)| value.contains("private_key")));
        assert!(headers.contains(&("x-custom".to_owned(), "1".to_owned())));
    }

    fn route_with_protocols(protocols: &[&str]) -> RouteTarget {
        RouteTarget {
            route_target_id: "rt".to_owned(),
            version_id: None,
            channel_id: "ch".to_owned(),
            upstream_model: "up".to_owned(),
            protocols: protocols.iter().map(|value| (*value).to_owned()).collect(),
            normalize_targets: BTreeMap::new(),
            priority: 10,
            weight: 1,
        }
    }

    fn with_normalize_targets(
        mut route: RouteTarget,
        entry_protocol: &str,
        target_protocol: &str,
    ) -> RouteTarget {
        route
            .normalize_targets
            .insert(entry_protocol.to_owned(), target_protocol.to_owned());
        route
    }

    #[test]
    fn route_transform_is_derived_from_entry_and_upstream_protocols() {
        // 入口协议在路由 protocols 中 → 透传。
        assert_eq!(
            resolve_route_transform(&route_with_protocols(&["openai_chat"]), ENTRY_PROTOCOL),
            Some(RouteTransform::Passthrough)
        );
        assert_eq!(
            resolve_route_transform(
                &route_with_protocols(&["anthropic_messages", "openai_chat"]),
                ENTRY_PROTOCOL
            ),
            Some(RouteTransform::Passthrough)
        );
        // 空 protocols 按默认 openai_chat 处理 → 透传。
        assert_eq!(
            resolve_route_transform(&route_with_protocols(&[]), ENTRY_PROTOCOL),
            Some(RouteTransform::Passthrough)
        );
        // 入口不在 protocols：按顺序选首个已实现上游协议翻译。
        assert_eq!(
            resolve_route_transform(
                &route_with_protocols(&["openai_chat", "openai_responses"]),
                "anthropic_messages"
            ),
            Some(RouteTransform::Canonical {
                upstream_protocol: "openai_chat"
            })
        );
        assert_eq!(
            resolve_route_transform(
                &route_with_protocols(&["anthropic_messages", "openai_responses"]),
                ENTRY_PROTOCOL
            ),
            Some(RouteTransform::Canonical {
                upstream_protocol: "anthropic_messages"
            })
        );
        // 同协议入口 → passthrough（即使 protocols 还有其他协议）。
        assert_eq!(
            resolve_route_transform(
                &route_with_protocols(&["anthropic_messages", "openai_responses"]),
                "anthropic_messages"
            ),
            Some(RouteTransform::Passthrough)
        );
        // 路由不含任何已实现上游协议 → 跳过。
        assert_eq!(
            resolve_route_transform(
                &route_with_protocols(&["openai_images", "ark_video"]),
                ENTRY_PROTOCOL
            ),
            None
        );
        // 首项未实现、次项已实现 → 选次项翻译。
        assert_eq!(
            resolve_route_transform(
                &route_with_protocols(&["openai_images", "openai_responses"]),
                ENTRY_PROTOCOL
            ),
            Some(RouteTransform::Canonical {
                upstream_protocol: "openai_responses"
            })
        );
        // Gemini generateContent 已实现：可作翻译目标与同协议透传。
        assert_eq!(
            resolve_route_transform(
                &route_with_protocols(&["gemini_generate_content"]),
                ENTRY_PROTOCOL
            ),
            Some(RouteTransform::Canonical {
                upstream_protocol: "gemini_generate_content"
            })
        );
        assert_eq!(
            resolve_route_transform(
                &route_with_protocols(&["gemini_generate_content"]),
                "gemini_generate_content"
            ),
            Some(RouteTransform::Passthrough)
        );
        assert!(route_supports_entry(
            &route_with_protocols(&["gemini_generate_content"]),
            ENTRY_PROTOCOL
        ));
        assert_eq!(
            RouteTransform::Canonical {
                upstream_protocol: "openai_responses"
            }
            .upstream_protocol("anthropic_messages"),
            "openai_responses"
        );
        assert_eq!(
            RouteTransform::Passthrough.upstream_protocol("anthropic_messages"),
            "anthropic_messages"
        );
    }

    #[test]
    fn route_transform_selects_first_capable_upstream_protocol() {
        use mf_proto::ir::{ChatRequest, Message, Role};
        let request = ChatRequest {
            model: "m".to_owned(),
            messages: vec![Message::text(Role::User, "hi")],
            stop: vec!["END".to_owned()],
            ..ChatRequest::default()
        };
        let route = route_with_protocols(&["openai_responses", "anthropic_messages"]);
        assert_eq!(
            resolve_route_transform_for_request(&route, ENTRY_PROTOCOL, &request),
            Some(RouteTransform::Canonical {
                upstream_protocol: "anthropic_messages"
            })
        );
        // 全部不满足能力时保留首个已实现协议作为回退（管线据此返回 unsupported_capability）。
        let only_responses = route_with_protocols(&["openai_responses"]);
        assert_eq!(
            resolve_route_transform_for_request(&only_responses, ENTRY_PROTOCOL, &request),
            Some(RouteTransform::Canonical {
                upstream_protocol: "openai_responses"
            })
        );
        // 入口在 protocols 中始终 passthrough。
        let passthrough_route = route_with_protocols(&["anthropic_messages", ENTRY_PROTOCOL]);
        assert_eq!(
            resolve_route_transform_for_request(&passthrough_route, ENTRY_PROTOCOL, &request),
            Some(RouteTransform::Passthrough)
        );
        // 无已实现上游协议时跳过。
        let unimplemented = route_with_protocols(&["openai_images"]);
        assert_eq!(
            resolve_route_transform_for_request(&unimplemented, ENTRY_PROTOCOL, &request),
            None
        );
        // Gemini 已实现且支持 stop/top_k，能力选择可选它。
        let gemini_route = route_with_protocols(&["openai_responses", "gemini_generate_content"]);
        assert_eq!(
            resolve_route_transform_for_request(&gemini_route, ENTRY_PROTOCOL, &request),
            Some(RouteTransform::Canonical {
                upstream_protocol: "gemini_generate_content"
            })
        );
    }

    #[test]
    fn route_transform_honors_configured_normalize_target() {
        use mf_proto::ir::{ChatRequest, Message, Role};
        let request = ChatRequest {
            model: "m".to_owned(),
            messages: vec![Message::text(Role::User, "hi")],
            ..ChatRequest::default()
        };
        let protocols = ["openai_chat", "openai_responses"];
        // 配置目标在 protocols 中且能力满足 → 优先选 openai_responses（非首个 openai_chat）。
        let configured = with_normalize_targets(
            route_with_protocols(&protocols),
            "anthropic_messages",
            "openai_responses",
        );
        assert_eq!(
            resolve_route_transform(&configured, "anthropic_messages"),
            Some(RouteTransform::Canonical {
                upstream_protocol: "openai_responses"
            })
        );
        assert_eq!(
            resolve_route_transform_for_request(&configured, "anthropic_messages", &request),
            Some(RouteTransform::Canonical {
                upstream_protocol: "openai_responses"
            })
        );
        // 未配置 → 回退首个已实现协议。
        assert_eq!(
            resolve_route_transform_for_request(
                &route_with_protocols(&protocols),
                "anthropic_messages",
                &request
            ),
            Some(RouteTransform::Canonical {
                upstream_protocol: "openai_chat"
            })
        );
        // 配置目标不在 protocols 中 → 回退首个可用协议。
        let target_not_declared = with_normalize_targets(
            route_with_protocols(&protocols),
            "anthropic_messages",
            "anthropic_messages",
        );
        assert_eq!(
            resolve_route_transform_for_request(
                &target_not_declared,
                "anthropic_messages",
                &request
            ),
            Some(RouteTransform::Canonical {
                upstream_protocol: "openai_chat"
            })
        );
        // 显式配置目标能力不满足（stop × openai_responses）时仍保持配置目标，
        // 由管线返回 unsupported_capability，而不是静默切换其他协议。
        let stop_request = ChatRequest {
            model: "m".to_owned(),
            messages: vec![Message::text(Role::User, "hi")],
            stop: vec!["END".to_owned()],
            ..ChatRequest::default()
        };
        assert_eq!(
            resolve_route_transform_for_request(&configured, "anthropic_messages", &stop_request),
            Some(RouteTransform::Canonical {
                upstream_protocol: "openai_responses"
            })
        );
        // 透传入口即使配置了 normalize_targets 仍走 passthrough。
        let passthrough = with_normalize_targets(
            route_with_protocols(&protocols),
            "openai_chat",
            "openai_responses",
        );
        assert_eq!(
            resolve_route_transform(&passthrough, "openai_chat"),
            Some(RouteTransform::Passthrough)
        );
        assert_eq!(
            resolve_route_transform_for_request(&passthrough, "openai_chat", &request),
            Some(RouteTransform::Passthrough)
        );
    }

    fn key_cfg(id: &str, weight: i32) -> ChannelKeyCfg {
        ChannelKeyCfg {
            id: id.to_owned(),
            channel_id: "ch".to_owned(),
            label: id.to_owned(),
            secret_ciphertext: "v1:abc".to_owned(),
            status: "active".to_owned(),
            weight,
            expires_at: None,
        }
    }

    fn channel_with_keys(keys: Vec<ChannelKeyCfg>) -> ChannelCfg {
        ChannelCfg {
            id: "ch".to_owned(),
            name: "chan".to_owned(),
            base_url: "https://api.example.com".to_owned(),
            protocol_base_urls: BTreeMap::new(),
            cost_discount_bp: 10_000,
            status: "active".to_owned(),
            auth_type: "bearer".to_owned(),
            auth_header_name: "Authorization".to_owned(),
            auth_value_prefix: "Bearer ".to_owned(),
            auth_query_name: String::new(),
            extra_headers: Vec::new(),
            extra_query: Vec::new(),
            service_account_email: String::new(),
            service_account_token_uri: String::new(),
            service_account_scope: String::new(),
            keys,
        }
    }

    #[test]
    fn ordered_keys_rotate_and_cooled_keys_only_when_all_cooled() {
        use super::cooldown::{CooldownTracker, FAILURE_THRESHOLD};
        use std::time::{Duration, Instant};
        let channel = channel_with_keys(vec![key_cfg("k1", 1), key_cfg("k2", 1)]);
        let now = DateTime::parse_from_rfc3339("2026-12-31T00:00:00+08:00").unwrap();
        let at = Instant::now();
        let cooldown = CooldownTracker::new(Duration::from_secs(30));
        let mut rng = StdRng::seed_from_u64(1);
        assert_eq!(
            ordered_channel_keys_with_binding(&channel, None, now, &mut rng, &cooldown, at).len(),
            2
        );
        for _ in 0..FAILURE_THRESHOLD {
            cooldown.record_failure("key:k1", at, None);
        }
        let keys = ordered_channel_keys_with_binding(&channel, None, now, &mut rng, &cooldown, at);
        assert_eq!(keys.len(), 1);
        assert_eq!(keys[0].id, "k2");
        for _ in 0..FAILURE_THRESHOLD {
            cooldown.record_failure("key:k2", at, None);
        }
        let fallback =
            ordered_channel_keys_with_binding(&channel, None, now, &mut rng, &cooldown, at);
        assert_eq!(fallback.len(), 2, "all cooled keys are used as fallback");
    }

    #[test]
    fn prefer_non_cooling_channels_filters_only_when_some_ready() {
        use super::cooldown::{CooldownTracker, FAILURE_THRESHOLD};
        use std::time::{Duration, Instant};
        let route = route_with_protocols(&["openai_chat"]);
        let ch1 = channel_with_keys(vec![key_cfg("k1", 1)]);
        let mut ch2 = channel_with_keys(vec![key_cfg("k2", 1)]);
        ch2.id = "ch2".to_owned();
        let candidates = vec![
            RouteCandidate {
                route: &route,
                channel: &ch1,
                transform: RouteTransform::Passthrough,
            },
            RouteCandidate {
                route: &route,
                channel: &ch2,
                transform: RouteTransform::Passthrough,
            },
        ];
        let cooldown = CooldownTracker::new(Duration::from_secs(30));
        let at = Instant::now();
        for _ in 0..FAILURE_THRESHOLD {
            cooldown.record_failure("channel:ch", at, None);
        }
        let filtered = prefer_non_cooling_channels(candidates, &cooldown, at);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].channel.id, "ch2");
        for _ in 0..FAILURE_THRESHOLD {
            cooldown.record_failure("channel:ch2", at, None);
        }
        let fallback = prefer_non_cooling_channels(
            vec![RouteCandidate {
                route: &route,
                channel: &ch1,
                transform: RouteTransform::Passthrough,
            }],
            &cooldown,
            at,
        );
        assert_eq!(fallback.len(), 1, "all cooled fallback keeps channels");
    }

    #[test]
    fn secret_cache_is_capacity_bounded() {
        use crate::infra::crypto::decrypt_secret;
        use base64::engine::general_purpose::STANDARD;
        use base64::Engine;
        use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
        use ring::rand::{SecureRandom, SystemRandom};
        let key = [3u8; 32];
        let encrypt = |plain: &str| {
            let unbound = UnboundKey::new(&AES_256_GCM, &key).unwrap();
            let sealing = LessSafeKey::new(unbound);
            let mut nonce_bytes = [0u8; 12];
            SystemRandom::new().fill(&mut nonce_bytes).unwrap();
            let nonce = Nonce::assume_unique_for_key(nonce_bytes);
            let mut out = plain.as_bytes().to_vec();
            sealing
                .seal_in_place_append_tag(nonce, Aad::empty(), &mut out)
                .unwrap();
            let mut payload = nonce_bytes.to_vec();
            payload.extend_from_slice(&out);
            format!("v1:{}", STANDARD.encode(payload))
        };
        let cache = SecretCache::default();
        for index in 0..(MAX_SECRET_CACHE_ENTRIES + 5) {
            let ciphertext = encrypt("secret");
            assert_eq!(decrypt_secret(&key, &ciphertext).unwrap(), "secret");
            let key_cfg = ChannelKeyCfg {
                id: format!("k-{index}"),
                channel_id: "ch".to_owned(),
                label: "l".to_owned(),
                secret_ciphertext: ciphertext,
                status: "active".to_owned(),
                weight: 1,
                expires_at: None,
            };
            assert_eq!(cache.decrypt(&key_cfg, &key).unwrap(), "secret");
            assert!(cache.len() <= MAX_SECRET_CACHE_ENTRIES);
        }
        assert!(!cache.is_empty());
    }
}
