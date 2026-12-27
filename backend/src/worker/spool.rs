//! 网关 spool 文件补投：扫描 `GATEWAY_SPOOL_DIR/*.json` → XADD `mf-usage:stream`，
//! 成功后移动到 `done/`，失败保留待下次扫描；非法文件保留并告警。

use anyhow::{anyhow, Result};
use redis::aio::MultiplexedConnection;
use serde_json::Value;
use std::path::Path;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SpoolReport {
    pub scanned: usize,
    pub ingested: usize,
    pub invalid: usize,
    pub failed: usize,
}

pub async fn scan_spool_once(
    conn: &mut MultiplexedConnection,
    spool_dir: &Path,
    stream: &str,
) -> Result<SpoolReport> {
    let mut report = SpoolReport::default();
    let mut dir = match tokio::fs::read_dir(spool_dir).await {
        Ok(dir) => dir,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(report),
        Err(err) => return Err(anyhow!("read spool dir {}: {err}", spool_dir.display())),
    };

    let mut paths = Vec::new();
    while let Some(entry) = dir
        .next_entry()
        .await
        .map_err(|err| anyhow!("read spool dir entry: {err}"))?
    {
        let file_type = match entry.file_type().await {
            Ok(file_type) => file_type,
            Err(err) => {
                tracing::warn!(error = %err, "spool entry file_type failed");
                continue;
            }
        };
        if !file_type.is_file() {
            continue;
        }
        let path = entry.path();
        let is_json = path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("json"));
        if is_json {
            paths.push(path);
        }
    }
    paths.sort();

    for path in paths {
        report.scanned += 1;
        let content = match tokio::fs::read_to_string(&path).await {
            Ok(content) => content,
            Err(err) => {
                tracing::warn!(path = %path.display(), error = %err, "failed to read spool file; keeping for retry");
                report.failed += 1;
                continue;
            }
        };
        let parsed: Value = match serde_json::from_str(&content) {
            Ok(value) => value,
            Err(err) => {
                tracing::warn!(path = %path.display(), error = %err, "invalid JSON in spool file; keeping file");
                report.invalid += 1;
                continue;
            }
        };
        let request_id = parsed
            .get("request_id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
            .or_else(|| {
                path.file_stem()
                    .and_then(|stem| stem.to_str())
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(str::to_owned)
            });
        let Some(request_id) = request_id else {
            tracing::warn!(path = %path.display(), "spool file missing request_id; keeping file");
            report.invalid += 1;
            continue;
        };
        let schema_version = parsed
            .get("schema_version")
            .and_then(Value::as_i64)
            .unwrap_or(1);
        let add_result: redis::RedisResult<String> = redis::cmd("XADD")
            .arg(stream)
            .arg("*")
            .arg("schema_version")
            .arg(schema_version.to_string())
            .arg("request_id")
            .arg(&request_id)
            .arg("payload")
            .arg(&content)
            .query_async(conn)
            .await;
        match add_result {
            Ok(_) => {
                report.ingested += 1;
                match archive_spool_file(spool_dir, &path).await {
                    Ok(archived) => {
                        tracing::info!(
                            request_id = %request_id,
                            source = %path.display(),
                            archived = %archived.display(),
                            "spool file replayed into usage stream"
                        );
                    }
                    Err(err) => {
                        tracing::warn!(
                            request_id = %request_id,
                            error = %err,
                            "spool file replayed but archive/remove failed"
                        );
                    }
                }
            }
            Err(err) => {
                tracing::warn!(
                    request_id = %request_id,
                    error = %err,
                    "XADD spool event failed; keeping file for retry"
                );
                report.failed += 1;
            }
        }
    }
    Ok(report)
}

async fn archive_spool_file(spool_dir: &Path, path: &Path) -> Result<std::path::PathBuf> {
    let done_dir = spool_dir.join("done");
    tokio::fs::create_dir_all(&done_dir)
        .await
        .map_err(|err| anyhow!("create {}: {err}", done_dir.display()))?;
    let file_name = path
        .file_name()
        .ok_or_else(|| anyhow!("spool path has no file name: {}", path.display()))?;
    let destination = done_dir.join(file_name);
    if destination.exists() {
        let _ = tokio::fs::remove_file(&destination).await;
    }
    match tokio::fs::rename(path, &destination).await {
        Ok(()) => Ok(destination),
        Err(rename_err) => {
            // 跨卷/目标占用时退化为删除已投递文件。
            tokio::fs::remove_file(path).await.map_err(|remove_err| {
                anyhow!(
                    "rename {} -> {} failed ({rename_err}); remove failed ({remove_err})",
                    path.display(),
                    destination.display()
                )
            })?;
            Ok(destination)
        }
    }
}
