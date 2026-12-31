//! 快照 HTTP 客户端：拉取内部快照（条件请求/304）与节点心跳上报。

use super::compile::{compile_snapshot, CompiledSnapshot};
use super::dto::SnapshotPayload;
use crate::config::GatewayConfig;
use serde::Serialize;
use serde_json::Value;
use std::time::Duration;

#[derive(Debug)]
pub enum SnapshotFetchError {
    Http(String),
    Status(u16),
    Decode(String),
    Compile(String),
}

impl std::fmt::Display for SnapshotFetchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SnapshotFetchError::Http(err) => write!(f, "snapshot http error: {err}"),
            SnapshotFetchError::Status(status) => write!(f, "snapshot endpoint status {status}"),
            SnapshotFetchError::Decode(err) => write!(f, "snapshot decode error: {err}"),
            SnapshotFetchError::Compile(err) => write!(f, "snapshot compile error: {err}"),
        }
    }
}

/// 拉取快照；304 或 `{not_modified:true}` 返回 `Ok(None)`。
pub async fn fetch_snapshot(
    client: &reqwest::Client,
    config: &GatewayConfig,
    since_revision: Option<i64>,
    since_fx_revision: Option<i64>,
) -> Result<Option<CompiledSnapshot>, SnapshotFetchError> {
    let base = config.internal_url.as_deref().ok_or_else(|| {
        SnapshotFetchError::Http("GATEWAY_INTERNAL_URL is not configured".to_owned())
    })?;
    let token = config.internal_token.as_deref().ok_or_else(|| {
        SnapshotFetchError::Http("GATEWAY_INTERNAL_TOKEN is not configured".to_owned())
    })?;
    let mut url = format!(
        "{}/internal/gateway/v1/snapshot",
        base.trim_end_matches('/')
    );
    let mut query = Vec::new();
    if let Some(revision) = since_revision {
        query.push(format!("since_revision={revision}"));
    }
    if let Some(revision) = since_fx_revision {
        query.push(format!("since_fx_revision={revision}"));
    }
    if !query.is_empty() {
        url.push('?');
        url.push_str(&query.join("&"));
    }
    let response = client
        .get(&url)
        .header("X-Gateway-Token", token)
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|err| SnapshotFetchError::Http(err.to_string()))?;
    let status = response.status();
    if status.as_u16() == 304 {
        return Ok(None);
    }
    if !status.is_success() {
        return Err(SnapshotFetchError::Status(status.as_u16()));
    }
    let body = tokio::time::timeout(Duration::from_secs(10), response.bytes())
        .await
        .map_err(|_| SnapshotFetchError::Http("snapshot response body timed out".to_owned()))?
        .map_err(|err| SnapshotFetchError::Http(err.to_string()))?;
    let value: Value =
        serde_json::from_slice(&body).map_err(|err| SnapshotFetchError::Decode(err.to_string()))?;
    if value
        .get("not_modified")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        return Ok(None);
    }
    let payload: SnapshotPayload =
        serde_json::from_value(value).map_err(|err| SnapshotFetchError::Decode(err.to_string()))?;
    // 快照编译包含价格表映射编译，CPU 较重，放到阻塞线程池避免卡住 async runtime。
    let compiled = tokio::task::spawn_blocking(move || compile_snapshot(&payload))
        .await
        .map_err(|err| SnapshotFetchError::Compile(err.to_string()))?
        .map_err(SnapshotFetchError::Compile)?;
    Ok(Some(compiled))
}

#[derive(Clone, Debug, Serialize)]
pub struct HeartbeatBody {
    pub node_id: String,
    pub config_revision: i64,
    pub fx_revision: i64,
    pub started_at: String,
}

pub async fn send_heartbeat(
    client: &reqwest::Client,
    config: &GatewayConfig,
    body: &HeartbeatBody,
) -> Result<(), String> {
    let Some(base) = config.internal_url.as_deref() else {
        return Ok(());
    };
    let Some(token) = config.internal_token.as_deref() else {
        return Ok(());
    };
    let url = format!(
        "{}/internal/gateway/v1/nodes/heartbeat",
        base.trim_end_matches('/')
    );
    let response = client
        .post(&url)
        .header("X-Gateway-Token", token)
        .timeout(Duration::from_secs(5))
        .json(body)
        .send()
        .await
        .map_err(|err| err.to_string())?;
    if !response.status().is_success() {
        return Err(format!("heartbeat status {}", response.status()));
    }
    Ok(())
}
