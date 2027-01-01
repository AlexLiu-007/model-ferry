//! 超级管理员运维监控摘要：数据库连接、Redis 容量与 Worker Prometheus 指标。

use crate::api::routes::admin::RequireSuperAdmin;
use crate::state::AppState;
use axum::extract::State;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{json, Value};
use std::time::Duration;

const QUERY_TIMEOUT: Duration = Duration::from_secs(2);
const DASHBOARD_TIMEOUT: Duration = Duration::from_secs(4);
const DASHBOARD_WINDOW_SECS: i64 = 6 * 60 * 60;
const DASHBOARD_STEP_SECS: i64 = 60;
const DEFAULT_PROMETHEUS_URL: &str = "http://prometheus.monitoring.svc.cluster.local:9090";

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/health", get(system_health))
        .route("/dashboard", get(system_dashboard))
        .nest("/dlq", super::dlq::router())
}

async fn system_health(
    State(state): State<AppState>,
    RequireSuperAdmin(_admin): RequireSuperAdmin,
) -> Response {
    let database = database_summary(&state).await;
    let redis = redis_summary(&state).await;
    let prometheus_url = std::env::var("PROMETHEUS_URL")
        .ok()
        .map(|value| value.trim().trim_end_matches('/').to_owned())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| DEFAULT_PROMETHEUS_URL.to_owned());
    let worker = worker_summary(&prometheus_url).await;

    let db_up = database["up"].as_bool().unwrap_or(false);
    let redis_up = redis["up"].as_bool().unwrap_or(false);
    let worker_healthy = worker["healthy"].as_bool().unwrap_or(false);
    let status = if db_up && redis_up && worker_healthy {
        "ok"
    } else {
        "degraded"
    };
    Json(json!({
        "status": status,
        "database": database,
        "redis": redis,
        "worker": worker,
    }))
    .into_response()
}

#[derive(Clone)]
struct QuerySpec {
    expr: &'static str,
    label: Option<&'static str>,
    label_key: Option<&'static str>,
}

#[derive(Clone)]
struct PanelSpec {
    id: &'static str,
    title: &'static str,
    unit: &'static str,
    queries: Vec<QuerySpec>,
}

fn dashboard_panels() -> (Vec<PanelSpec>, Vec<PanelSpec>) {
    let stats = vec![
        PanelSpec {
            id: "heartbeat_age",
            title: "Worker 心跳延迟",
            unit: "秒",
            queries: vec![QuerySpec {
                expr: "time() - mf_worker_loop_heartbeat_timestamp_seconds",
                label: Some("心跳延迟"),
                label_key: None,
            }],
        },
        PanelSpec {
            id: "stream_lag",
            title: "消费组积压",
            unit: "条",
            queries: vec![QuerySpec {
                expr: "mf_worker_stream_lag",
                label: Some("积压"),
                label_key: None,
            }],
        },
        PanelSpec {
            id: "stream_pending",
            title: "待确认条目",
            unit: "条",
            queries: vec![QuerySpec {
                expr: "mf_worker_stream_pending",
                label: Some("待确认"),
                label_key: None,
            }],
        },
        PanelSpec {
            id: "dlq_length",
            title: "死信队列长度",
            unit: "条",
            queries: vec![QuerySpec {
                expr: "mf_worker_dlq_length",
                label: Some("死信"),
                label_key: None,
            }],
        },
    ];
    let charts = vec![
        PanelSpec {
            id: "events_by_outcome",
            title: "使用事件吞吐（按结果）",
            unit: "次/秒",
            queries: vec![QuerySpec {
                expr: "sum by (outcome) (rate(mf_worker_events_total[5m]))",
                label: None,
                label_key: Some("outcome"),
            }],
        },
        PanelSpec {
            id: "stream_trend",
            title: "队列积压 / 待确认 / 死信",
            unit: "条",
            queries: vec![
                QuerySpec { expr: "mf_worker_stream_lag", label: Some("积压"), label_key: None },
                QuerySpec { expr: "mf_worker_stream_pending", label: Some("待确认"), label_key: None },
                QuerySpec { expr: "mf_worker_dlq_length", label: Some("死信"), label_key: None },
            ],
        },
        PanelSpec {
            id: "batch_p95",
            title: "批次处理耗时 P95（秒）",
            unit: "秒",
            queries: vec![QuerySpec {
                expr: "histogram_quantile(0.95, sum(rate(mf_worker_batch_process_duration_seconds_bucket[5m])) by (le))",
                label: Some("P95"),
                label_key: None,
            }],
        },
        PanelSpec {
            id: "redis_reconnects",
            title: "Redis 重连 / 读取超时（5 分钟增量）",
            unit: "次",
            queries: vec![
                QuerySpec {
                    expr: "sum by (reason) (increase(mf_worker_redis_reconnects_total[5m]))",
                    label: None,
                    label_key: Some("reason"),
                },
                QuerySpec {
                    expr: "increase(mf_worker_read_timeouts_total[5m])",
                    label: Some("读取超时"),
                    label_key: None,
                },
            ],
        },
        PanelSpec {
            id: "dependencies",
            title: "依赖与 PostgreSQL 连接数",
            unit: "",
            queries: vec![
                QuerySpec { expr: "mf_worker_redis_up", label: Some("Worker Redis 可用"), label_key: None },
                QuerySpec { expr: "mf_worker_db_up", label: Some("Worker 数据库可用"), label_key: None },
                QuerySpec { expr: "mf_api_db_up", label: Some("API 数据库可用"), label_key: None },
                QuerySpec { expr: "sum(mf_api_db_server_connections)", label: Some("PG 总连接数"), label_key: None },
                QuerySpec { expr: "max(mf_api_db_max_connections)", label: Some("PG 最大连接数"), label_key: None },
            ],
        },
        PanelSpec {
            id: "periodic_tasks",
            title: "FX / 对账任务延迟（秒）",
            unit: "秒",
            queries: vec![
                QuerySpec { expr: "time() - mf_worker_fx_last_success_timestamp_seconds", label: Some("FX 延迟"), label_key: None },
                QuerySpec { expr: "time() - mf_worker_reconcile_last_success_timestamp_seconds", label: Some("对账延迟"), label_key: None },
            ],
        },
    ];
    (stats, charts)
}

fn translate_dashboard_label(key: Option<&str>, raw: &str) -> String {
    match (key, raw) {
        (Some("outcome"), "inserted") => "已写入".to_owned(),
        (Some("outcome"), "acked") => "已确认".to_owned(),
        (Some("outcome"), "duplicate") => "重复".to_owned(),
        (Some("outcome"), "failed") => "失败".to_owned(),
        (Some("outcome"), "dead_lettered") => "进入死信".to_owned(),
        (Some("outcome"), "claimed") => "认领".to_owned(),
        (Some("outcome"), "replayed") => "重放".to_owned(),
        (Some("outcome"), "skipped") => "跳过".to_owned(),
        (Some("reason"), "read_error") => "读取错误".to_owned(),
        (Some("reason"), "timeout") => "超时".to_owned(),
        (_, value) => value.to_owned(),
    }
}

async fn query_prometheus_range(
    client: &reqwest::Client,
    base: &str,
    spec: &QuerySpec,
    start: i64,
    end: i64,
) -> Option<Value> {
    let url = format!(
        "{base}/api/v1/query_range?query={}&start={start}&end={end}&step={DASHBOARD_STEP_SECS}",
        encode_query_component(spec.expr)
    );
    let response = client.get(url).send().await.ok()?.error_for_status().ok()?;
    let payload: Value = response.json().await.ok()?;
    let results = payload.pointer("/data/result")?.as_array()?;
    let mut series = Vec::new();
    for item in results {
        let metric = item.get("metric");
        let values = item.get("values")?.as_array()?;
        let raw_label = spec
            .label_key
            .and_then(|key| metric.and_then(|metric| metric.get(key))?.as_str())
            .or(spec.label)
            .unwrap_or("值");
        let points: Vec<Value> = values
            .iter()
            .filter_map(|pair| {
                let array = pair.as_array()?;
                let time = array.first()?.as_f64()?;
                let value = array.get(1)?.as_str()?.parse::<f64>().ok()?;
                value.is_finite().then(|| json!([time, value]))
            })
            .collect();
        if points.is_empty() {
            continue;
        }
        series.push(json!({
            "label": translate_dashboard_label(spec.label_key, raw_label),
            "points": points,
        }));
    }
    Some(json!(series))
}

async fn panel_value(
    client: &reqwest::Client,
    base: &str,
    spec: &PanelSpec,
    start: i64,
    end: i64,
) -> (Value, bool) {
    let mut series = Vec::new();
    let mut any_points = false;
    for query in &spec.queries {
        if let Some(Value::Array(items)) =
            query_prometheus_range(client, base, query, start, end).await
        {
            for item in items {
                let has_points = item
                    .get("points")
                    .and_then(Value::as_array)
                    .is_some_and(|points| !points.is_empty());
                any_points = any_points || has_points;
                series.push(item);
            }
        }
    }
    let value = series
        .iter()
        .filter_map(|item| {
            item.get("points")?
                .as_array()?
                .last()?
                .as_array()?
                .get(1)?
                .as_f64()
        })
        .next();
    (
        json!({
            "id": spec.id,
            "title": spec.title,
            "unit": spec.unit,
            "value": value,
            "series": series,
        }),
        any_points,
    )
}

async fn system_dashboard(
    State(state): State<AppState>,
    RequireSuperAdmin(_admin): RequireSuperAdmin,
) -> Response {
    let _ = state;
    let prometheus_url = std::env::var("PROMETHEUS_URL")
        .ok()
        .map(|value| value.trim().trim_end_matches('/').to_owned())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| DEFAULT_PROMETHEUS_URL.to_owned());
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0);
    let start = now - DASHBOARD_WINDOW_SECS;
    let client = match reqwest::Client::builder()
        .timeout(DASHBOARD_TIMEOUT)
        .build()
    {
        Ok(client) => client,
        Err(_) => {
            return Json(json!({
                "available": false,
                "window_secs": DASHBOARD_WINDOW_SECS,
                "step_secs": DASHBOARD_STEP_SECS,
                "stats": [],
                "charts": [],
            }))
            .into_response();
        }
    };
    let (stat_specs, chart_specs) = dashboard_panels();
    let gather = async {
        let mut stats = Vec::with_capacity(stat_specs.len());
        let mut charts = Vec::with_capacity(chart_specs.len());
        let mut available = false;
        for spec in &stat_specs {
            let (panel, ok) = panel_value(&client, &prometheus_url, spec, start, now).await;
            available = available || ok;
            stats.push(panel);
        }
        for spec in &chart_specs {
            let (panel, ok) = panel_value(&client, &prometheus_url, spec, start, now).await;
            available = available || ok;
            charts.push(panel);
        }
        (stats, charts, available)
    };
    let Ok((stats, charts, available)) = tokio::time::timeout(DASHBOARD_TIMEOUT, gather).await
    else {
        return Json(json!({
            "available": false,
            "window_secs": DASHBOARD_WINDOW_SECS,
            "step_secs": DASHBOARD_STEP_SECS,
            "stats": [],
            "charts": [],
        }))
        .into_response();
    };
    Json(json!({
        "available": available,
        "window_secs": DASHBOARD_WINDOW_SECS,
        "step_secs": DASHBOARD_STEP_SECS,
        "stats": stats,
        "charts": charts,
    }))
    .into_response()
}

async fn database_summary(state: &AppState) -> Value {
    let writer = state.db.writer();
    let pool_size = writer.size();
    let pool_idle = writer.num_idle();
    let query = tokio::time::timeout(QUERY_TIMEOUT, async {
        let max_connections: String =
            sqlx::query_scalar("SELECT current_setting('max_connections')")
                .fetch_one(writer)
                .await?;
        let states: Vec<(String, i64)> = sqlx::query_as(
            "SELECT COALESCE(state, 'unknown'), count(*)::bigint \
             FROM pg_stat_activity WHERE datname = current_database() \
             GROUP BY COALESCE(state, 'unknown') ORDER BY 1",
        )
        .fetch_all(writer)
        .await?;
        Ok::<(String, Vec<(String, i64)>), sqlx::Error>((max_connections, states))
    })
    .await;
    match query {
        Ok(Ok((max_connections, states))) => {
            let total: i64 = states.iter().map(|(_, count)| *count).sum();
            json!({
                "up": true,
                "max_connections": max_connections.trim().parse::<i64>().unwrap_or(0),
                "total_connections": total,
                "states": states.into_iter().map(|(state, count)| json!({"state": state, "count": count})).collect::<Vec<_>>(),
                "pool": {"size": pool_size, "idle": pool_idle},
            })
        }
        _ => json!({
            "up": false,
            "pool": {"size": pool_size, "idle": pool_idle},
        }),
    }
}

async fn redis_summary(state: &AppState) -> Value {
    let snapshot = state.request_ids.metrics_snapshot().await;
    json!({
        "up": snapshot.redis_up,
        "keys": snapshot.db_keys,
        "used_memory_bytes": snapshot.used_memory_bytes,
        "alert_threshold": snapshot.alert_threshold,
        "capacity_exceeded": snapshot.capacity_exceeded,
    })
}

async fn worker_summary(prometheus_url: &str) -> Value {
    let client = match reqwest::Client::builder().timeout(QUERY_TIMEOUT).build() {
        Ok(client) => client,
        Err(_) => return json!({"available": false, "healthy": false}),
    };
    let gather = async {
        let heartbeat_age = prom_scalar(
            &client,
            prometheus_url,
            "time() - mf_worker_loop_heartbeat_timestamp_seconds",
        )
        .await;
        let lag = prom_scalar(&client, prometheus_url, "mf_worker_stream_lag").await;
        let pending = prom_scalar(&client, prometheus_url, "mf_worker_stream_pending").await;
        let dlq = prom_scalar(&client, prometheus_url, "mf_worker_dlq_length").await;
        let redis_up = prom_scalar(&client, prometheus_url, "mf_worker_redis_up").await;
        let db_up = prom_scalar(&client, prometheus_url, "mf_worker_db_up").await;
        let last_persist = prom_scalar(
            &client,
            prometheus_url,
            "mf_worker_last_persist_success_timestamp_seconds",
        )
        .await;
        let fx_last = prom_scalar(
            &client,
            prometheus_url,
            "mf_worker_fx_last_success_timestamp_seconds",
        )
        .await;
        let reconcile_last = prom_scalar(
            &client,
            prometheus_url,
            "mf_worker_reconcile_last_success_timestamp_seconds",
        )
        .await;
        (
            heartbeat_age,
            lag,
            pending,
            dlq,
            redis_up,
            db_up,
            last_persist,
            fx_last,
            reconcile_last,
        )
    };
    let Ok((
        heartbeat_age,
        lag,
        pending,
        dlq,
        redis_up,
        db_up,
        last_persist,
        fx_last,
        reconcile_last,
    )) = tokio::time::timeout(QUERY_TIMEOUT, gather).await
    else {
        return json!({"available": false, "healthy": false});
    };
    let available = [
        heartbeat_age,
        lag,
        pending,
        dlq,
        redis_up,
        db_up,
        last_persist,
        fx_last,
        reconcile_last,
    ]
    .iter()
    .any(Option::is_some);
    if !available {
        return json!({"available": false, "healthy": false});
    }
    let last_persist_age_secs =
        last_persist
            .filter(|timestamp| *timestamp > 0.0)
            .map(|timestamp| {
                (std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|duration| duration.as_secs_f64())
                    .unwrap_or(timestamp)
                    - timestamp)
                    .max(0.0)
            });
    let age_secs = |timestamp: Option<f64>| {
        timestamp.filter(|value| *value > 0.0).map(|value| {
            (std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_secs_f64())
                .unwrap_or(value)
                - value)
                .max(0.0)
        })
    };
    let fx_last_success_age_secs = age_secs(fx_last);
    let reconcile_last_success_age_secs = age_secs(reconcile_last);
    let healthy = heartbeat_age.is_some_and(|age| age <= 30.0)
        && redis_up.is_some_and(|value| value >= 1.0)
        && db_up.is_some_and(|value| value >= 1.0);
    json!({
        "available": true,
        "healthy": healthy,
        "heartbeat_age_secs": heartbeat_age,
        "last_persist_age_secs": last_persist_age_secs,
        "fx_last_success_age_secs": fx_last_success_age_secs,
        "reconcile_last_success_age_secs": reconcile_last_success_age_secs,
        "stream_lag": lag,
        "stream_pending": pending,
        "dlq_length": dlq,
        "redis_up": redis_up,
        "db_up": db_up,
    })
}

fn encode_query_component(raw: &str) -> String {
    let mut encoded = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

async fn prom_scalar(client: &reqwest::Client, base: &str, query: &str) -> Option<f64> {
    let url = format!(
        "{base}/api/v1/query?query={}",
        encode_query_component(query)
    );
    let response = client.get(url).send().await.ok()?.error_for_status().ok()?;
    let payload: Value = response.json().await.ok()?;
    payload
        .pointer("/data/result/0/value/1")?
        .as_str()?
        .parse::<f64>()
        .ok()
}
