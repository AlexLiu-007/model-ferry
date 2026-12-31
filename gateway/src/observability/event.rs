//! 计费事件 XADD `mf-usage:stream`；失败写本地 spool 文件 `{GATEWAY_SPOOL_DIR}/{request_id}.json`。

use crate::infra::redis::redis_command_timeout;
use crate::state::AppState;
use serde_json::Value;

pub const USAGE_STREAM_KEY: &str = "mf-usage:stream";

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
    let tmp_path = dir.join(format!(".{safe_id}.{}.tmp", uuid::Uuid::new_v4().simple()));
    // 先写临时文件再原子 rename，避免进程崩溃留下半截 JSON 被 spool 扫描误判或丢失。
    if let Err(err) = tokio::fs::write(&tmp_path, event_json.as_bytes()).await {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(format!("write spool temp file failed: {err}"));
    }
    if let Err(err) = tokio::fs::rename(&tmp_path, &path).await {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(format!("commit spool file failed: {err}"));
    }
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
            let mut command = redis::cmd("XADD");
            command.arg(USAGE_STREAM_KEY);
            // 默认 0 不裁剪：XADD MAXLEN 会删除尚未消费/待重投的 pending 事件，
            // 生产流量高于 worker 消费速度时会造成静默丢账。需要限长时显式配置。
            if state.config.usage_stream_maxlen > 0 {
                command
                    .arg("MAXLEN")
                    .arg("~")
                    .arg(state.config.usage_stream_maxlen);
            }
            let result = redis_command_timeout(
                state.config.redis_timeout_ms,
                command
                    .arg("*")
                    .arg("schema_version")
                    .arg("1")
                    .arg("request_id")
                    .arg(request_id)
                    .arg("payload")
                    .arg(&event_json)
                    .query_async::<String>(&mut conn),
            )
            .await;
            if let Err(err) = result {
                state.redis.invalidate().await;
                add_error = Some(err);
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
