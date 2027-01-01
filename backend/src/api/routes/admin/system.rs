//! 超级管理员运维监控摘要：数据库连接、Redis 容量、Worker Prometheus 指标与 Grafana 入口。

use crate::api::routes::admin::RequireSuperAdmin;
use crate::state::AppState;
use axum::extract::State;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{json, Value};
use std::time::Duration;

const QUERY_TIMEOUT: Duration = Duration::from_secs(2);
const DEFAULT_PROMETHEUS_URL: &str = "http://prometheus.monitoring.svc.cluster.local:9090";
const DEFAULT_GRAFANA_URL: &str = "https://mf-grafana.alex.cn";

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/health", get(system_health))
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
    let grafana_url = std::env::var("GRAFANA_PUBLIC_URL")
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| DEFAULT_GRAFANA_URL.to_owned());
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
        "grafana_url": grafana_url,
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
