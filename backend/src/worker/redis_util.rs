//! Redis RESP 值解析与连接辅助（worker 内部使用，不依赖 redis 的 streams 特性）。

use anyhow::{anyhow, Result};
use redis::aio::MultiplexedConnection;

pub async fn connect(client: &redis::Client) -> Result<MultiplexedConnection> {
    client
        .get_multiplexed_async_connection()
        .await
        .map_err(|err| anyhow!("connect redis: {err}"))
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
