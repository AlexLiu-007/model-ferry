//! Redis RESP 值解析与连接辅助（worker 内部使用，不依赖 redis 的 streams 特性）。

use anyhow::{anyhow, Result};
use redis::aio::MultiplexedConnection;
use std::time::Duration;

/// 阻塞流读取的额外响应超时宽限：超过 `block_ms + 该值` 未收到回复即判定连接失效。
pub const STREAM_TIMEOUT_GRACE_MS: u64 = 5_000;
/// 非阻塞 worker Redis 命令的响应超时，避免死连接永久挂起周期任务。
const COMMAND_RESPONSE_TIMEOUT: Duration = Duration::from_secs(30);

/// worker 非阻塞 Redis 连接配置。redis 1.8.5 默认 `response_timeout = 500ms`
/// 对普通命令过短；这里放宽到 30s，同时避免 `None` 导致死连接永久挂起。
pub fn connection_config() -> redis::AsyncConnectionConfig {
    redis::AsyncConnectionConfig::new().set_response_timeout(Some(COMMAND_RESPONSE_TIMEOUT))
}

/// 流消费连接配置：响应超时必须大于 `XREADGROUP BLOCK <block_ms>`（BUG-085），
/// 但要有界以便 Redis/网络半开连接时消费循环能感知错误并重连。
pub fn stream_connection_config(block_ms: u64) -> redis::AsyncConnectionConfig {
    let timeout =
        Duration::from_millis(block_ms.saturating_add(STREAM_TIMEOUT_GRACE_MS).max(1_000));
    redis::AsyncConnectionConfig::new().set_response_timeout(Some(timeout))
}

pub async fn connect(client: &redis::Client) -> Result<MultiplexedConnection> {
    client
        .get_multiplexed_async_connection_with_config(&connection_config())
        .await
        .map_err(|err| anyhow!("connect redis: {err}"))
}

pub async fn connect_stream(
    client: &redis::Client,
    block_ms: u64,
) -> Result<MultiplexedConnection> {
    client
        .get_multiplexed_async_connection_with_config(&stream_connection_config(block_ms))
        .await
        .map_err(|err| anyhow!("connect redis stream: {err}"))
}

pub fn value_as_array(value: &redis::Value) -> &[redis::Value] {
    match value {
        redis::Value::Array(items) => items.as_slice(),
        _ => &[],
    }
}

pub fn value_to_string(value: &redis::Value) -> Option<String> {
    match value {
        redis::Value::BulkString(bytes) => Some(String::from_utf8_lossy(bytes).into_owned()),
        redis::Value::SimpleString(text) => Some(text.clone()),
        redis::Value::VerbatimString { text, .. } => Some(text.clone()),
        redis::Value::Int(number) => Some(number.to_string()),
        redis::Value::Double(number) => Some(number.to_string()),
        _ => None,
    }
}

pub fn value_to_i64(value: &redis::Value) -> Option<i64> {
    match value {
        redis::Value::Int(number) => Some(*number),
        other => value_to_string(other).and_then(|raw| raw.trim().parse::<i64>().ok()),
    }
}

pub fn value_to_u64(value: &redis::Value) -> Option<u64> {
    match value {
        redis::Value::Int(number) => u64::try_from(*number).ok(),
        other => value_to_string(other).and_then(|raw| raw.trim().parse::<u64>().ok()),
    }
}
