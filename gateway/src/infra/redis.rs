//! Redis 连接管理（惰性连接、失败快速返回并可重连；pub/sub 独立连接）。

use redis::aio::{MultiplexedConnection, PubSub};
use redis::Client;
use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{Mutex, OwnedMutexGuard};

/// 包裹 Redis 命令：`timeout_ms == 0` 关闭超时；超时按 Redis 错误返回并由调用方 invalidate/按 strict/soft 语义处理。
pub async fn redis_command_timeout<T, F>(timeout_ms: u64, future: F) -> Result<T, String>
where
    F: Future<Output = Result<T, redis::RedisError>>,
{
    if timeout_ms == 0 {
        return future.await.map_err(|err| err.to_string());
    }
    match tokio::time::timeout(Duration::from_millis(timeout_ms), future).await {
        Ok(result) => result.map_err(|err| err.to_string()),
        Err(_) => Err(format!("redis command timed out after {timeout_ms}ms")),
    }
}

pub struct RedisHandle {
    client: Client,
    connection: Mutex<Option<MultiplexedConnection>>,
    /// 热账本冷启动单飞锁：同一租户热键缺失时只允许一个请求查询 PG 并初始化。
    cold_start_locks: Mutex<HashMap<String, Arc<Mutex<()>>>>,
}

impl RedisHandle {
    pub fn new(url: &str) -> Result<Self, redis::RedisError> {
        let client = Client::open(url)?;
        Ok(Self {
            client,
            connection: Mutex::new(None),
            cold_start_locks: Mutex::new(HashMap::new()),
        })
    }

    /// 获取租户级单飞锁（同一租户冷启动串行化，避免高并发下重复查 PG）。
    pub async fn tenant_lock(&self, tenant_id: &str) -> OwnedMutexGuard<()> {
        let lock = {
            let mut map = self.cold_start_locks.lock().await;
            map.entry(tenant_id.to_owned())
                .or_insert_with(|| Arc::new(Mutex::new(())))
                .clone()
        };
        lock.lock_owned().await
    }

    pub async fn connection(&self) -> Result<MultiplexedConnection, redis::RedisError> {
        let mut guard = self.connection.lock().await;
        if let Some(connection) = guard.as_ref() {
            return Ok(connection.clone());
        }
        let connection = self.client.get_multiplexed_async_connection().await?;
        *guard = Some(connection.clone());
        Ok(connection)
    }

    pub async fn invalidate(&self) {
        *self.connection.lock().await = None;
    }

    pub async fn ping(&self) -> bool {
        let Ok(mut conn) = self.connection().await else {
            return false;
        };
        let result = tokio::time::timeout(
            Duration::from_secs(2),
            redis::cmd("PING").query_async::<String>(&mut conn),
        )
        .await;
        match result {
            Ok(Ok(value)) if value == "PONG" => true,
            _ => {
                self.invalidate().await;
                false
            }
        }
    }

    pub async fn subscribe(&self, channel: &str) -> Result<PubSub, redis::RedisError> {
        let mut pubsub = self.client.get_async_pubsub().await?;
        pubsub.subscribe(channel).await?;
        Ok(pubsub)
    }

    pub fn client(&self) -> &Client {
        &self.client
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn timeout_helper_reports_timeout_and_zero_disables() {
        let pending = || async {
            let result: Result<(), redis::RedisError> = std::future::pending().await;
            result
        };
        let err = redis_command_timeout(10, pending()).await.unwrap_err();
        assert!(err.contains("timed out"), "err={err}");
        let immediate: Result<i32, redis::RedisError> = Ok(7);
        assert_eq!(
            redis_command_timeout(0, std::future::ready(immediate))
                .await
                .unwrap(),
            7
        );
        let zero_pending = async {
            tokio::time::timeout(
                Duration::from_millis(10),
                redis_command_timeout(0, async {
                    let result: Result<(), redis::RedisError> = std::future::pending().await;
                    result
                }),
            )
            .await
        };
        assert!(zero_pending.await.is_err(), "0 disables timeout");
    }
}
