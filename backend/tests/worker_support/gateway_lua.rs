#![allow(dead_code)]

//! 复刻 `gateway/src/ledger/mod.rs` 的 RESERVE_LUA / COMMIT_LUA / REFUND_LUA（逐字一致），
//! 供 BUG-083 回归测试验证 worker 对账修复热键后的 strict 在途预留结算语义。

use mf_admin::worker::redis_util;
use redis::aio::MultiplexedConnection;

const GATEWAY_RESERVE_LUA: &str = r#"
local bal_key = KEYS[1]
local frozen_key = KEYS[2]
local rsv_key = KEYS[3]
local gen_key = KEYS[4]
local gen_seq_key = KEYS[5]
local init_avail = tonumber(ARGV[1])
local init_frozen = tonumber(ARGV[2])
local amount = tonumber(ARGV[3])
local tenant_id = ARGV[4]
local rsv_ttl = tonumber(ARGV[5])
local hot_ttl = tonumber(ARGV[6])
local now_ms = tonumber(ARGV[7])

local gen
if redis.call('EXISTS', bal_key) == 0 then
  local seq = redis.call('INCR', gen_seq_key)
  gen = tostring(seq)
  redis.call('SET', gen_key, gen, 'EX', hot_ttl)
  redis.call('SET', bal_key, init_avail, 'EX', hot_ttl)
  redis.call('SET', frozen_key, init_frozen, 'EX', hot_ttl)
else
  if redis.call('EXISTS', frozen_key) == 0 then
    redis.call('SET', frozen_key, init_frozen, 'EX', hot_ttl)
  end
  local current = redis.call('GET', gen_key)
  if not current then
    local seq = redis.call('INCR', gen_seq_key)
    gen = tostring(seq)
    redis.call('SET', gen_key, gen, 'EX', hot_ttl)
  else
    gen = current
    redis.call('EXPIRE', gen_key, hot_ttl)
  end
  redis.call('EXPIRE', bal_key, hot_ttl)
  redis.call('EXPIRE', frozen_key, hot_ttl)
end

if redis.call('EXISTS', rsv_key) == 1 then
  return {2, tonumber(redis.call('GET', bal_key) or '0'), gen}
end
local bal = tonumber(redis.call('GET', bal_key) or '0')
local frozen = tonumber(redis.call('GET', frozen_key) or '0')
if bal < 0 or (amount > 0 and bal < amount) then
  return {0, bal, gen}
end
if amount > 0 then
  bal = bal - amount
  frozen = frozen + amount
  redis.call('SET', bal_key, bal, 'EX', hot_ttl)
  redis.call('SET', frozen_key, frozen, 'EX', hot_ttl)
  redis.call('HSET', rsv_key, 'tenant_id', tenant_id, 'amount', amount, 'mode', 'strict', 'gen', gen, 'expires_at', now_ms + rsv_ttl * 1000, 'created_at', now_ms)
  redis.call('EXPIRE', rsv_key, rsv_ttl)
else
  redis.call('SET', bal_key, bal, 'EX', hot_ttl)
  redis.call('SET', frozen_key, frozen, 'EX', hot_ttl)
end
return {1, bal, gen}
"#;

const GATEWAY_COMMIT_LUA: &str = r#"
local bal_key = KEYS[1]
local frozen_key = KEYS[2]
local rsv_key = KEYS[3]
local gen_key = KEYS[4]
local gen_seq_key = KEYS[5]
local init_avail = tonumber(ARGV[1])
local init_frozen = tonumber(ARGV[2])
local reserve = tonumber(ARGV[3])
local actual = tonumber(ARGV[4])
local receipt_gen = ARGV[5]
local hot_ttl = tonumber(ARGV[6])

if redis.call('EXISTS', bal_key) == 0 then
  local seq = redis.call('INCR', gen_seq_key)
  local gen = tostring(seq)
  local bal = init_avail - actual
  local frozen = init_frozen
  if frozen < 0 then frozen = 0 end
  redis.call('SET', gen_key, gen, 'EX', hot_ttl)
  redis.call('SET', bal_key, bal, 'EX', hot_ttl)
  redis.call('SET', frozen_key, frozen, 'EX', hot_ttl)
  if redis.call('EXISTS', rsv_key) == 1 then
    redis.call('DEL', rsv_key)
  end
  return {bal, frozen, gen}
end

if redis.call('EXISTS', frozen_key) == 0 then
  redis.call('SET', frozen_key, 0, 'EX', hot_ttl)
end
local current_gen = redis.call('GET', gen_key)
if not current_gen then
  local seq = redis.call('INCR', gen_seq_key)
  current_gen = tostring(seq)
  redis.call('SET', gen_key, current_gen, 'EX', hot_ttl)
else
  redis.call('EXPIRE', gen_key, hot_ttl)
end
local bal = tonumber(redis.call('GET', bal_key) or '0')
local frozen = tonumber(redis.call('GET', frozen_key) or '0')
if current_gen == receipt_gen then
  bal = bal + reserve - actual
  frozen = frozen - reserve
  if frozen < 0 then frozen = 0 end
else
  bal = bal - actual
end
redis.call('SET', bal_key, bal, 'EX', hot_ttl)
redis.call('SET', frozen_key, frozen, 'EX', hot_ttl)
if redis.call('EXISTS', rsv_key) == 1 then
  redis.call('DEL', rsv_key)
end
return {bal, frozen, current_gen}
"#;

const GATEWAY_REFUND_LUA: &str = r#"
local bal_key = KEYS[1]
local frozen_key = KEYS[2]
local rsv_key = KEYS[3]
local gen_key = KEYS[4]
local gen_seq_key = KEYS[5]
local init_avail = tonumber(ARGV[1])
local init_frozen = tonumber(ARGV[2])
local reserve = tonumber(ARGV[3])
local receipt_gen = ARGV[4]
local hot_ttl = tonumber(ARGV[5])

if redis.call('EXISTS', bal_key) == 0 then
  local seq = redis.call('INCR', gen_seq_key)
  local gen = tostring(seq)
  local bal = init_avail
  local frozen = init_frozen
  if frozen < 0 then frozen = 0 end
  redis.call('SET', gen_key, gen, 'EX', hot_ttl)
  redis.call('SET', bal_key, bal, 'EX', hot_ttl)
  redis.call('SET', frozen_key, frozen, 'EX', hot_ttl)
  if redis.call('EXISTS', rsv_key) == 1 then
    redis.call('DEL', rsv_key)
  end
  return {bal, frozen, gen}
end

if redis.call('EXISTS', frozen_key) == 0 then
  redis.call('SET', frozen_key, 0, 'EX', hot_ttl)
end
local current_gen = redis.call('GET', gen_key)
if not current_gen then
  local seq = redis.call('INCR', gen_seq_key)
  current_gen = tostring(seq)
  redis.call('SET', gen_key, current_gen, 'EX', hot_ttl)
else
  redis.call('EXPIRE', gen_key, hot_ttl)
end
local bal = tonumber(redis.call('GET', bal_key) or '0')
local frozen = tonumber(redis.call('GET', frozen_key) or '0')
if current_gen == receipt_gen then
  bal = bal + reserve
  frozen = frozen - reserve
  if frozen < 0 then frozen = 0 end
end
redis.call('SET', bal_key, bal, 'EX', hot_ttl)
redis.call('SET', frozen_key, frozen, 'EX', hot_ttl)
if redis.call('EXISTS', rsv_key) == 1 then
  redis.call('DEL', rsv_key)
end
return {bal, frozen, current_gen}
"#;

async fn eval_lua(
    conn: &mut MultiplexedConnection,
    script: &str,
    keys: &[String],
    args: &[String],
) -> redis::Value {
    let mut command = redis::cmd("EVAL");
    command.arg(script).arg(keys.len() as i64);
    for key in keys {
        command.arg(key);
    }
    for arg in args {
        command.arg(arg);
    }
    command.query_async(conn).await.expect("EVAL")
}

fn parse_triple(value: &redis::Value) -> (i64, i64, String) {
    let parts = redis_util::value_as_array(value);
    let first = parts
        .first()
        .and_then(redis_util::value_to_i64)
        .unwrap_or(i64::MIN);
    let second = parts
        .get(1)
        .and_then(redis_util::value_to_i64)
        .unwrap_or(i64::MIN);
    let third = parts
        .get(2)
        .and_then(redis_util::value_to_string)
        .unwrap_or_default();
    (first, second, third)
}

fn hot_keys(tenant: &str, request_id: &str) -> Vec<String> {
    vec![
        format!("mf-bal:{tenant}"),
        format!("mf-frozen:{tenant}"),
        format!("mf-rsv:{request_id}"),
        format!("mf-gen:{tenant}"),
        format!("mf-gen-seq:{tenant}"),
    ]
}

#[allow(clippy::too_many_arguments)]
pub async fn gateway_reserve(
    conn: &mut MultiplexedConnection,
    tenant: &str,
    request_id: &str,
    init_avail: i64,
    init_frozen: i64,
    amount: i64,
    rsv_ttl: i64,
    hot_ttl: i64,
    now_ms: i64,
) -> String {
    let reply = eval_lua(
        conn,
        GATEWAY_RESERVE_LUA,
        &hot_keys(tenant, request_id),
        &[
            init_avail.to_string(),
            init_frozen.to_string(),
            amount.to_string(),
            tenant.to_owned(),
            rsv_ttl.to_string(),
            hot_ttl.to_string(),
            now_ms.to_string(),
        ],
    )
    .await;
    let (status, bal, gen) = parse_triple(&reply);
    assert_eq!(status, 1, "gateway reserve should succeed");
    assert_eq!(bal, init_avail - amount);
    gen
}

#[allow(clippy::too_many_arguments)]
pub async fn gateway_commit(
    conn: &mut MultiplexedConnection,
    tenant: &str,
    request_id: &str,
    init_avail: i64,
    init_frozen: i64,
    reserve: i64,
    actual: i64,
    receipt_gen: &str,
    hot_ttl: i64,
) -> (i64, i64, String) {
    let reply = eval_lua(
        conn,
        GATEWAY_COMMIT_LUA,
        &hot_keys(tenant, request_id),
        &[
            init_avail.to_string(),
            init_frozen.to_string(),
            reserve.to_string(),
            actual.to_string(),
            receipt_gen.to_owned(),
            hot_ttl.to_string(),
        ],
    )
    .await;
    parse_triple(&reply)
}

#[allow(clippy::too_many_arguments)]
pub async fn gateway_refund(
    conn: &mut MultiplexedConnection,
    tenant: &str,
    request_id: &str,
    init_avail: i64,
    init_frozen: i64,
    reserve: i64,
    receipt_gen: &str,
    hot_ttl: i64,
) -> (i64, i64, String) {
    let reply = eval_lua(
        conn,
        GATEWAY_REFUND_LUA,
        &hot_keys(tenant, request_id),
        &[
            init_avail.to_string(),
            init_frozen.to_string(),
            reserve.to_string(),
            receipt_gen.to_owned(),
            hot_ttl.to_string(),
        ],
    )
    .await;
    parse_triple(&reply)
}
