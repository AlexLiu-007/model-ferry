//! Redis 连接管理（惰性连接、失败快速返回并可重连；pub/sub 独立连接）。

use redis::aio::{MultiplexedConnection, PubSub};
use redis::Client;
use std::time::Duration;
use tokio::sync::Mutex;

pub struct RedisHandle {
    client: Client,
    connection: Mutex<Option<MultiplexedConnection>>,
}

impl RedisHandle {
    pub fn new(url: &str) -> Result<Self, redis::RedisError> {
        let client = Client::open(url)?;
        Ok(Self {
            client,
            connection: Mutex::new(None),
        })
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
