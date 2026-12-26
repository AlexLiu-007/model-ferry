//! 计费事件 XADD `mf-usage:stream`；失败写本地 spool 文件 `{GATEWAY_SPOOL_DIR}/{request_id}.json`。

use crate::state::AppState;
use serde_json::Value;

pub const USAGE_STREAM_KEY: &str = "mf-usage:stream";
pub const USAGE_STREAM_MAXLEN: usize = 100_000;

/// 写入 spool 文件（返回路径或错误描述）。
pub async fn spool_event(
    state: &AppState,
    request_id: &str,
    event_json: &str,
) -> Result<String, String> {
    let dir = &state.config.spool_dir;
    tokio::fs::create_dir_all(dir)
        .await
        .map_err(|err| format!("create spool dir failed: {err}"))?;
    let safe_id: String = request_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let path = dir.join(format!("{safe_id}.json"));
    tokio::fs::write(&path, event_json.as_bytes())
        .await
        .map_err(|err| format!("write spool file failed: {err}"))?;
    Ok(path.display().to_string())
}

/// 发送事件：XADD stream（fields: schema_version, request_id, payload）；失败落 spool。
pub async fn emit_usage_event(state: &AppState, request_id: &str, event: &Value) {
    let event_json = match serde_json::to_string(event) {
        Ok(text) => text,
        Err(err) => {
            tracing::error!(error = %err, request_id, "failed to serialize usage event");
            return;
        }
    };
    let mut add_error: Option<String> = None;
    match state.redis.connection().await {
        Ok(mut conn) => {
            let result: Result<String, redis::RedisError> = redis::cmd("XADD")
                .arg(USAGE_STREAM_KEY)
                .arg("MAXLEN")
                .arg("~")
                .arg(USAGE_STREAM_MAXLEN)
                .arg("*")
                .arg("schema_version")
                .arg("1")
                .arg("request_id")
                .arg(request_id)
                .arg("payload")
                .arg(&event_json)
                .query_async(&mut conn)
                .await;
            if let Err(err) = result {
                state.redis.invalidate().await;
                add_error = Some(err.to_string());
            }
        }
        Err(err) => {
            add_error = Some(err.to_string());
        }
    }
    if let Some(err) = add_error {
        tracing::error!(
            error = %err,
            request_id,
            "XADD mf-usage:stream failed; writing spool file"
        );
        if let Err(spool_err) = spool_event(state, request_id, &event_json).await {
            tracing::error!(error = %spool_err, request_id, "failed to write spool event");
        }
    }
}
