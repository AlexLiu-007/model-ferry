//! 租户/租户+模型 + Key 级 RPM/TPM 原子限流（Redis Lua，60 个一秒桶滚动窗口）。
//!
//! - 每层两个维度：RPM（每次请求 1）与 TPM（按本次估算 Token 数）；
//! - 请求命中顺序：租户+模型规则 → 租户级规则 → 平台默认限流（开关打开时）→ 不限流；
//! - 模型规则使用独立 `tenant:model:{alias_id}` 桶，其他模型不占用该桶；
//! - Key 级限制始终独立生效，并与选中的租户/模型桶单次 Lua 原子检查；
//! - 四桶单次 Lua 原子检查：任一维度不足则不写入任何桶（不会出现 RPM 已扣、TPM 拒绝的半更新）；
//! - 固定 60 个一秒时间片桶，单请求成本 O(1)（与 QPS/限额无关），且保持“任意 60 秒内
//!   总量不超过 limit”的语义；当前滑窗 ZSET 方案在限额 1e6 时会出现 O(N) 扫描；
//! - 使用 Redis TIME 统一时钟；按最早时间片失效计算实际 Retry-After；TTL 120s 回收。

use crate::api::error::ApiError;
use crate::config::GatewayConfig;
use crate::infra::redis::{redis_command_timeout, RedisHandle};
use crate::snapshot::{PlatformRateLimitCfg, RateLimitRuleCfg, TenantRateLimitCfg, VirtualKeyCfg};
use redis::Script;
use std::sync::Arc;

const WINDOW_SECS: i64 = 60;
const WINDOW_MS: i64 = WINDOW_SECS * 1000;

const BUCKET_LUA: &str = r#"
local window = tonumber(ARGV[1])
local tpm_amount = tonumber(ARGV[2])
local time = redis.call('TIME')
local now_sec = tonumber(time[1])
local plans = {}
for i = 1, 4 do
  local limit = tonumber(ARGV[2 + i])
  if limit and limit > 0 then
    local amount = 1
    if i == 2 or i == 4 then
      amount = tpm_amount
    end
    if amount > limit then
      return {0, i, window * 1000, 0}
    end
    local entries = redis.call('HGETALL', KEYS[i])
    local total = 0
    local expired = {}
    local active = {}
    for j = 1, #entries, 2 do
      local sec = tonumber(entries[j])
      local amt = tonumber(entries[j + 1]) or 0
      if sec and sec > now_sec - window and sec <= now_sec then
        total = total + amt
        active[#active + 1] = {sec, amt}
      else
        expired[#expired + 1] = entries[j]
      end
    end
    if total + amount > limit then
      table.sort(active, function(a, b) return a[1] < b[1] end)
      local need = total + amount - limit
      local retry = window
      for _, item in ipairs(active) do
        need = need - item[2]
        retry = item[1] + window - now_sec
        if need <= 0 then
          break
        end
      end
      if retry < 1 then
        retry = 1
      end
      if retry > window then
        retry = window
      end
      return {0, i, retry * 1000, total}
    end
    plans[i] = { expired = expired, amount = amount }
  end
end
for i = 1, 4 do
  if plans[i] then
    if #plans[i].expired > 0 then
      redis.call('HDEL', KEYS[i], unpack(plans[i].expired))
    end
    redis.call('HINCRBY', KEYS[i], tostring(now_sec), plans[i].amount)
    redis.call('PEXPIRE', KEYS[i], (window + 60) * 1000)
  end
end
return {1, 0, 0, 0}
"#;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RateLimitLimits {
    pub rpm: Option<i64>,
    pub tpm: Option<i64>,
}

impl RateLimitLimits {
    pub fn from_key(key: &VirtualKeyCfg) -> Self {
        Self {
            rpm: key.rpm_limit,
            tpm: key.tpm_limit,
        }
    }

    pub fn from_rule(rule: &RateLimitRuleCfg) -> Self {
        Self {
            rpm: rule.rpm_limit,
            tpm: rule.tpm_limit,
        }
    }

    fn is_unlimited(&self) -> bool {
        self.rpm.is_none() && self.tpm.is_none()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TenantRateScope {
    Tenant,
    TenantModel,
}

impl TenantRateScope {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Tenant => "tenant",
            Self::TenantModel => "tenant_model",
        }
    }
}

/// 解析本次请求适用的租户/模型限流：
/// 1. 租户+模型规则（exact alias_id）
/// 2. 租户级规则（alias_id NULL）
/// 3. 平台默认配置（开关打开时）
/// 4. 不限流（平台开关关闭时）
pub fn resolve_tenant_limits(
    rules: Option<&TenantRateLimitCfg>,
    alias_id: &str,
    platform: &PlatformRateLimitCfg,
) -> (RateLimitLimits, TenantRateScope) {
    if let Some(rule) = rules.and_then(|rules| rules.models.get(alias_id)) {
        return (
            RateLimitLimits::from_rule(rule),
            TenantRateScope::TenantModel,
        );
    }
    if let Some(rule) = rules.and_then(|rules| rules.tenant.as_ref()) {
        return (RateLimitLimits::from_rule(rule), TenantRateScope::Tenant);
    }
    if platform.enabled {
        return (
            RateLimitLimits {
                rpm: (platform.rpm_limit > 0).then_some(platform.rpm_limit),
                tpm: (platform.tpm_limit > 0).then_some(platform.tpm_limit),
            },
            TenantRateScope::Tenant,
        );
    }
    (
        RateLimitLimits {
            rpm: None,
            tpm: None,
        },
        TenantRateScope::Tenant,
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Bucket {
    TenantRpm = 1,
    TenantTpm = 2,
    KeyRpm = 3,
    KeyTpm = 4,
}

impl Bucket {
    fn from_index(index: i64) -> Self {
        match index {
            1 => Self::TenantRpm,
            2 => Self::TenantTpm,
            3 => Self::KeyRpm,
            _ => Self::KeyTpm,
        }
    }

    fn scope(self, tenant_scope: TenantRateScope) -> &'static str {
        match self {
            Self::TenantRpm | Self::TenantTpm => tenant_scope.as_str(),
            Self::KeyRpm | Self::KeyTpm => "key",
        }
    }

    fn dimension(self) -> &'static str {
        match self {
            Self::TenantRpm | Self::KeyRpm => "rpm",
            Self::TenantTpm | Self::KeyTpm => "tpm",
        }
    }

    fn label(self, tenant_scope: TenantRateScope) -> &'static str {
        match self {
            Self::TenantRpm => match tenant_scope {
                TenantRateScope::Tenant => "tenant requests-per-minute",
                TenantRateScope::TenantModel => "tenant model requests-per-minute",
            },
            Self::TenantTpm => match tenant_scope {
                TenantRateScope::Tenant => "tenant tokens-per-minute",
                TenantRateScope::TenantModel => "tenant model tokens-per-minute",
            },
            Self::KeyRpm => "requests-per-minute",
            Self::KeyTpm => "tokens-per-minute",
        }
    }
}

pub fn tenant_rpm_key(tenant_id: &str) -> String {
    format!("mf-rl:{{{tenant_id}}}:tenant:rpm")
}

pub fn tenant_tpm_key(tenant_id: &str) -> String {
    format!("mf-rl:{{{tenant_id}}}:tenant:tpm")
}

pub fn tenant_model_rpm_key(tenant_id: &str, alias_id: &str) -> String {
    format!("mf-rl:{{{tenant_id}}}:model:{alias_id}:rpm")
}

pub fn tenant_model_tpm_key(tenant_id: &str, alias_id: &str) -> String {
    format!("mf-rl:{{{tenant_id}}}:model:{alias_id}:tpm")
}

pub fn key_rpm_key(tenant_id: &str, key_id: &str) -> String {
    format!("mf-rl:{{{tenant_id}}}:key:{key_id}:rpm")
}

pub fn key_tpm_key(tenant_id: &str, key_id: &str) -> String {
    format!("mf-rl:{{{tenant_id}}}:key:{key_id}:tpm")
}

fn limit_arg(limit: Option<i64>) -> i64 {
    limit.filter(|value| *value > 0).unwrap_or(0)
}

/// 检查租户/模型规则级与 Key 级 RPM/TPM；返回 `Ok(())` 或 429/503 ApiError。
pub async fn check_rate_limits(
    redis: &Arc<RedisHandle>,
    config: &GatewayConfig,
    key: &VirtualKeyCfg,
    alias_id: &str,
    tenant_rules: Option<&TenantRateLimitCfg>,
    platform: &PlatformRateLimitCfg,
    estimated_tokens: i64,
) -> Result<(), ApiError> {
    let (tenant_limits, tenant_scope) = resolve_tenant_limits(tenant_rules, alias_id, platform);
    let key_limits = RateLimitLimits::from_key(key);
    if tenant_limits.is_unlimited() && key_limits.is_unlimited() {
        return Ok(());
    }
    let mut conn = match redis.connection().await {
        Ok(conn) => conn,
        Err(err) => {
            tracing::warn!(error = %err, "redis unavailable for rate limit");
            if config.strict_mode {
                return Err(ApiError::unavailable(
                    "billing_unavailable",
                    "Rate limiter backend is unavailable.",
                ));
            }
            return Ok(());
        }
    };
    let (tenant_rpm_key, tenant_tpm_key) = match tenant_scope {
        TenantRateScope::TenantModel => (
            tenant_model_rpm_key(&key.tenant_id, alias_id),
            tenant_model_tpm_key(&key.tenant_id, alias_id),
        ),
        TenantRateScope::Tenant => (
            tenant_rpm_key(&key.tenant_id),
            tenant_tpm_key(&key.tenant_id),
        ),
    };
    let result = redis_command_timeout(
        config.redis_timeout_ms,
        Script::new(BUCKET_LUA)
            .key(tenant_rpm_key)
            .key(tenant_tpm_key)
            .key(key_rpm_key(&key.tenant_id, &key.id))
            .key(key_tpm_key(&key.tenant_id, &key.id))
            .arg(WINDOW_SECS)
            .arg(estimated_tokens.max(0))
            .arg(limit_arg(tenant_limits.rpm))
            .arg(limit_arg(tenant_limits.tpm))
            .arg(limit_arg(key_limits.rpm))
            .arg(limit_arg(key_limits.tpm))
            .invoke_async::<Vec<i64>>(&mut conn),
    )
    .await;
    let values = match result {
        Ok(values) => values,
        Err(err) => {
            tracing::warn!(error = %err, "redis error during rate limit check");
            redis.invalidate().await;
            if config.strict_mode {
                return Err(ApiError::unavailable(
                    "billing_unavailable",
                    "Rate limiter backend is unavailable.",
                ));
            }
            return Ok(());
        }
    };
    if values.first().copied() == Some(1) {
        return Ok(());
    }
    let bucket = Bucket::from_index(values.get(1).copied().unwrap_or(4));
    let retry_ms = values
        .get(2)
        .copied()
        .unwrap_or(WINDOW_MS)
        .clamp(1, WINDOW_MS);
    let retry_after = ((retry_ms + 999) / 1000).clamp(1, 60) as u64;
    let limit = match bucket {
        Bucket::TenantRpm => tenant_limits.rpm,
        Bucket::TenantTpm => tenant_limits.tpm,
        Bucket::KeyRpm => key_limits.rpm,
        Bucket::KeyTpm => key_limits.tpm,
    };
    let scope = bucket.scope(tenant_scope);
    tracing::warn!(
        tenant_id = %key.tenant_id,
        key_id = %key.id,
        alias_id = alias_id,
        scope = scope,
        dimension = bucket.dimension(),
        limit = ?limit,
        retry_after_ms = retry_ms,
        "rate limit rejected request"
    );
    Err(ApiError::rate_limit(
        "rate_limit_exceeded",
        &format!("You exceeded your current {}.", bucket.label(tenant_scope)),
    )
    .with_retry_after(retry_after)
    .with_header("x-mf-ratelimit-scope", scope)
    .with_header("x-mf-ratelimit-dimension", bucket.dimension()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn rule(rpm: Option<i64>, tpm: Option<i64>) -> RateLimitRuleCfg {
        RateLimitRuleCfg {
            rpm_limit: rpm,
            tpm_limit: tpm,
        }
    }

    #[test]
    fn resolves_model_rule_then_tenant_rule_then_platform() {
        let platform = PlatformRateLimitCfg {
            enabled: true,
            rpm_limit: 100,
            tpm_limit: 1_000_000,
        };
        let mut rules = TenantRateLimitCfg::default();
        rules.tenant = Some(rule(Some(10), None));
        rules
            .models
            .insert("alias-a".to_owned(), rule(Some(2), Some(500)));

        let (model, scope) = resolve_tenant_limits(Some(&rules), "alias-a", &platform);
        assert_eq!(
            model,
            RateLimitLimits {
                rpm: Some(2),
                tpm: Some(500)
            }
        );
        assert_eq!(scope, TenantRateScope::TenantModel);

        let (tenant, scope) = resolve_tenant_limits(Some(&rules), "alias-b", &platform);
        assert_eq!(
            tenant,
            RateLimitLimits {
                rpm: Some(10),
                tpm: None
            }
        );
        assert_eq!(scope, TenantRateScope::Tenant);

        let (fallback, scope) = resolve_tenant_limits(None, "alias-b", &platform);
        assert_eq!(
            fallback,
            RateLimitLimits {
                rpm: Some(100),
                tpm: Some(1_000_000)
            }
        );
        assert_eq!(scope, TenantRateScope::Tenant);

        let disabled = PlatformRateLimitCfg {
            enabled: false,
            ..platform
        };
        let (none, _) = resolve_tenant_limits(None, "alias-b", &disabled);
        assert!(none.is_unlimited());
    }

    /// 纯逻辑复现 60 个一秒桶滑动窗口（不依赖 Redis）。
    #[derive(Default)]
    struct WindowState {
        slots: BTreeMap<i64, i64>,
    }

    impl WindowState {
        fn check(&mut self, now_sec: i64, limit: i64, amount: i64) -> Result<(), i64> {
            if amount > limit {
                return Err(WINDOW_MS);
            }
            self.slots.retain(|sec, _| *sec > now_sec - WINDOW_SECS);
            let total: i64 = self.slots.values().sum();
            if total + amount > limit {
                let mut need = total + amount - limit;
                let mut retry = WINDOW_SECS;
                for (sec, amt) in &self.slots {
                    need -= *amt;
                    retry = sec + WINDOW_SECS - now_sec;
                    if need <= 0 {
                        break;
                    }
                }
                return Err(retry.clamp(1, WINDOW_SECS) * 1000);
            }
            *self.slots.entry(now_sec).or_insert(0) += amount;
            Ok(())
        }
    }

    #[test]
    fn window_enforces_limit_and_expires_old_slots() {
        let mut bucket = WindowState::default();
        assert!(bucket.check(0, 2, 1).is_ok());
        assert!(bucket.check(0, 2, 1).is_ok());
        assert_eq!(
            bucket.check(0, 2, 1).expect_err("third request rejected"),
            WINDOW_MS
        );
        assert!(bucket.check(60, 2, 1).is_ok());
    }

    #[test]
    fn window_calculates_retry_from_oldest_slot() {
        let mut bucket = WindowState::default();
        assert!(bucket.check(10, 2, 1).is_ok());
        assert!(bucket.check(50, 2, 1).is_ok());
        let retry = bucket.check(50, 2, 1).expect_err("limit reached");
        assert_eq!(retry, 20_000, "oldest slot expires in 20s");
    }

    #[test]
    fn window_rejects_weight_above_capacity() {
        let mut bucket = WindowState::default();
        assert_eq!(bucket.check(0, 10, 11), Err(WINDOW_MS));
    }

    #[test]
    fn lua_checks_all_four_buckets_without_partial_write() {
        assert!(BUCKET_LUA.contains("for i = 1, 4 do"));
        assert!(BUCKET_LUA.contains("return {0, i, retry * 1000"));
        assert!(BUCKET_LUA.contains("HINCRBY"));
        let update_pos = BUCKET_LUA
            .find("redis.call('HINCRBY'")
            .expect("lua updates bucket state");
        let reject_pos = BUCKET_LUA.find("return {0, i").expect("lua rejects");
        assert!(
            reject_pos < update_pos,
            "reject path must run before any state update"
        );
    }
}
