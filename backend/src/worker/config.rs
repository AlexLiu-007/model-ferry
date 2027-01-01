//! `mf-worker` 运行配置（全部来自环境变量，附带默认值与校验）。

use std::path::PathBuf;

pub const DEFAULT_WORKER_GROUP: &str = "mf-worker";
pub const DEFAULT_BATCH_SIZE: usize = 50;
pub const DEFAULT_BLOCK_MS: u64 = 2000;
pub const DEFAULT_RETRY_MAX: u32 = 5;
pub const DEFAULT_RECONCILE_SECONDS: u64 = 60;
pub const DEFAULT_FX_CHECK_SECONDS: u64 = 30;
pub const DEFAULT_FX_HTTP_TIMEOUT_SECONDS: u64 = 10;
pub const DEFAULT_CLAIM_IDLE_MS: u64 = 60_000;
pub const DEFAULT_WORKER_CONCURRENCY: usize = 4;
pub const DEFAULT_REPLAY_INTERVAL_SECONDS: u64 = 30;
pub const DEFAULT_REPLAY_BATCH: usize = 50;
pub const DEFAULT_REPLAY_MAX_ATTEMPTS: u32 = 5;
pub const DEFAULT_WORKER_DB_MAX_CONNECTIONS: usize = 10;
pub const DEFAULT_WORKER_DB_ACQUIRE_TIMEOUT_SECS: u64 = 5;
pub const DEFAULT_WORKER_DB_IDLE_TIMEOUT_SECS: u64 = 120;
pub const DEFAULT_WORKER_DB_MAX_LIFETIME_SECS: u64 = 900;
pub const DEFAULT_WORKER_METRICS_ADDR: &str = "0.0.0.0:9091";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerConfig {
    pub database_url: String,
    pub redis_url: String,
    pub group: String,
    pub consumer_name: String,
    pub batch_size: usize,
    pub block_ms: u64,
    pub retry_max: u32,
    pub reconcile_seconds: u64,
    pub fx_check_seconds: u64,
    pub fx_http_timeout_seconds: u64,
    pub spool_dir: Option<PathBuf>,
    /// 待处理消息空闲多久后允许被 XCLAIM 重试（默认 60s，测试可注入 0）。
    pub claim_idle_ms: u64,
    /// 批次内并发落库数（默认 4，限制对 PG 的瞬时压力）。
    pub worker_concurrency: usize,
    /// 是否自动重投 DLQ 中可重试事件。
    pub dlq_replay_enabled: bool,
    /// DLQ 自动重投扫描周期（秒）。
    pub dlq_replay_interval_seconds: u64,
    /// 单次扫描 DLQ 条数上限。
    pub dlq_replay_batch: usize,
    /// 单条事件最多被重投次数。
    pub dlq_replay_max_attempts: u32,
    pub db_max_connections: u32,
    pub db_acquire_timeout_secs: u64,
    pub db_idle_timeout_secs: u64,
    pub db_max_lifetime_secs: u64,
    pub metrics_addr: String,
    pub metrics_token: Option<String>,
}

impl WorkerConfig {
    pub fn from_env() -> Result<Self, String> {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    /// 按给定查找函数读取配置（便于测试与 bin 复用）。
    pub fn from_lookup<F>(lookup: F) -> Result<Self, String>
    where
        F: Fn(&str) -> Option<String>,
    {
        let get = |name: &str| -> Option<String> {
            lookup(name)
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty())
        };
        let database_url = get("DATABASE_URL")
            .ok_or_else(|| "DATABASE_URL is required for mf-worker".to_owned())?;
        let redis_url =
            get("REDIS_URL").ok_or_else(|| "REDIS_URL is required for mf-worker".to_owned())?;
        let group = get("WORKER_GROUP").unwrap_or_else(|| DEFAULT_WORKER_GROUP.to_owned());
        let consumer_name = get("WORKER_CONSUMER_NAME").unwrap_or_else(default_consumer_name);
        let batch_size = parse_usize(
            "WORKER_BATCH_SIZE",
            get("WORKER_BATCH_SIZE"),
            DEFAULT_BATCH_SIZE,
        )?;
        let block_ms = parse_u64(
            "WORKER_BLOCK_MS",
            get("WORKER_BLOCK_MS"),
            DEFAULT_BLOCK_MS,
            0,
        )?;
        let retry_max = parse_u32(
            "WORKER_RETRY_MAX",
            get("WORKER_RETRY_MAX"),
            DEFAULT_RETRY_MAX,
        )?;
        let reconcile_seconds = parse_u64(
            "WORKER_RECONCILE_SECONDS",
            get("WORKER_RECONCILE_SECONDS"),
            DEFAULT_RECONCILE_SECONDS,
            1,
        )?;
        let fx_check_seconds = parse_u64(
            "WORKER_FX_CHECK_SECONDS",
            get("WORKER_FX_CHECK_SECONDS"),
            DEFAULT_FX_CHECK_SECONDS,
            1,
        )?;
        let fx_http_timeout_seconds = parse_u64(
            "FX_HTTP_TIMEOUT_SECONDS",
            get("FX_HTTP_TIMEOUT_SECONDS"),
            DEFAULT_FX_HTTP_TIMEOUT_SECONDS,
            1,
        )?;
        let spool_dir = get("GATEWAY_SPOOL_DIR").map(PathBuf::from);
        let claim_idle_ms = parse_u64(
            "WORKER_CLAIM_IDLE_MS",
            get("WORKER_CLAIM_IDLE_MS"),
            DEFAULT_CLAIM_IDLE_MS,
            0,
        )?;
        let worker_concurrency = parse_usize(
            "WORKER_CONCURRENCY",
            get("WORKER_CONCURRENCY"),
            DEFAULT_WORKER_CONCURRENCY,
        )?;
        if worker_concurrency > 64 {
            return Err("WORKER_CONCURRENCY must be <= 64".to_owned());
        }
        let dlq_replay_enabled = parse_bool(
            "WORKER_DLQ_REPLAY_ENABLED",
            get("WORKER_DLQ_REPLAY_ENABLED"),
            true,
        )?;
        let dlq_replay_interval_seconds = parse_u64(
            "WORKER_DLQ_REPLAY_INTERVAL_SECONDS",
            get("WORKER_DLQ_REPLAY_INTERVAL_SECONDS"),
            DEFAULT_REPLAY_INTERVAL_SECONDS,
            1,
        )?;
        let dlq_replay_batch = parse_usize(
            "WORKER_DLQ_REPLAY_BATCH",
            get("WORKER_DLQ_REPLAY_BATCH"),
            DEFAULT_REPLAY_BATCH,
        )?;
        let dlq_replay_max_attempts = parse_u32(
            "WORKER_DLQ_REPLAY_MAX_ATTEMPTS",
            get("WORKER_DLQ_REPLAY_MAX_ATTEMPTS"),
            DEFAULT_REPLAY_MAX_ATTEMPTS,
        )?;
        let db_max_connections = parse_usize(
            "WORKER_DB_MAX_CONNECTIONS",
            get("WORKER_DB_MAX_CONNECTIONS"),
            DEFAULT_WORKER_DB_MAX_CONNECTIONS,
        )?;
        if db_max_connections == 0 || db_max_connections > 100 {
            return Err("WORKER_DB_MAX_CONNECTIONS must be in 1..=100".to_owned());
        }
        let db_acquire_timeout_secs = parse_u64(
            "WORKER_DB_ACQUIRE_TIMEOUT_SECONDS",
            get("WORKER_DB_ACQUIRE_TIMEOUT_SECONDS"),
            DEFAULT_WORKER_DB_ACQUIRE_TIMEOUT_SECS,
            1,
        )?;
        let db_idle_timeout_secs = parse_u64(
            "WORKER_DB_IDLE_TIMEOUT_SECONDS",
            get("WORKER_DB_IDLE_TIMEOUT_SECONDS"),
            DEFAULT_WORKER_DB_IDLE_TIMEOUT_SECS,
            1,
        )?;
        let db_max_lifetime_secs = parse_u64(
            "WORKER_DB_MAX_LIFETIME_SECONDS",
            get("WORKER_DB_MAX_LIFETIME_SECONDS"),
            DEFAULT_WORKER_DB_MAX_LIFETIME_SECS,
            1,
        )?;
        let metrics_addr =
            get("WORKER_METRICS_ADDR").unwrap_or_else(|| DEFAULT_WORKER_METRICS_ADDR.to_owned());
        if metrics_addr.parse::<std::net::SocketAddr>().is_err() {
            return Err("WORKER_METRICS_ADDR must be host:port".to_owned());
        }
        let metrics_token = get("WORKER_METRICS_TOKEN");
        Ok(Self {
            database_url,
            redis_url,
            group,
            consumer_name,
            batch_size,
            block_ms,
            retry_max,
            reconcile_seconds,
            fx_check_seconds,
            fx_http_timeout_seconds,
            spool_dir,
            claim_idle_ms,
            worker_concurrency,
            dlq_replay_enabled,
            dlq_replay_interval_seconds,
            dlq_replay_batch,
            dlq_replay_max_attempts,
            db_max_connections: db_max_connections as u32,
            db_acquire_timeout_secs,
            db_idle_timeout_secs,
            db_max_lifetime_secs,
            metrics_addr,
            metrics_token,
        })
    }
}

pub fn default_consumer_name() -> String {
    let host = std::env::var("HOSTNAME")
        .or_else(|_| std::env::var("COMPUTERNAME"))
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "worker".to_owned());
    format!("{host}-{}", std::process::id())
}

fn parse_bool(name: &str, raw: Option<String>, default: bool) -> Result<bool, String> {
    match raw {
        None => Ok(default),
        Some(raw) => match raw.to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => Ok(true),
            "0" | "false" | "no" | "off" => Ok(false),
            _ => Err(format!("{name} must be a boolean")),
        },
    }
}

fn parse_u64(name: &str, raw: Option<String>, default: u64, min: u64) -> Result<u64, String> {
    match raw {
        None => Ok(default),
        Some(text) => {
            let value = text
                .parse::<u64>()
                .map_err(|_| format!("{name} must be a non-negative integer"))?;
            if value < min {
                return Err(format!("{name} must be >= {min}"));
            }
            Ok(value)
        }
    }
}

fn parse_u32(name: &str, raw: Option<String>, default: u32) -> Result<u32, String> {
    match raw {
        None => Ok(default),
        Some(text) => {
            let value = text
                .parse::<u32>()
                .map_err(|_| format!("{name} must be a non-negative integer"))?;
            if value == 0 {
                return Err(format!("{name} must be >= 1"));
            }
            Ok(value)
        }
    }
}

fn parse_usize(name: &str, raw: Option<String>, default: usize) -> Result<usize, String> {
    match raw {
        None => Ok(default),
        Some(text) => {
            let value = text
                .parse::<usize>()
                .map_err(|_| format!("{name} must be a positive integer"))?;
            if value == 0 {
                return Err(format!("{name} must be >= 1"));
            }
            Ok(value)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lookup<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |name| {
            pairs
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| (*value).to_owned())
        }
    }

    #[test]
    fn defaults_and_overrides() {
        let config = WorkerConfig::from_lookup(lookup(&[
            ("DATABASE_URL", "postgres://u@localhost/db"),
            ("REDIS_URL", "redis://127.0.0.1:6380/0"),
        ]))
        .expect("config");
        assert_eq!(config.group, "mf-worker");
        assert_eq!(config.batch_size, 50);
        assert_eq!(config.block_ms, 2000);
        assert_eq!(config.retry_max, 5);
        assert_eq!(config.reconcile_seconds, 60);
        assert_eq!(config.fx_check_seconds, 30);
        assert_eq!(config.fx_http_timeout_seconds, 10);
        assert_eq!(config.claim_idle_ms, 60_000);
        assert_eq!(config.worker_concurrency, 4);
        assert!(config.dlq_replay_enabled);
        assert_eq!(config.dlq_replay_interval_seconds, 30);
        assert_eq!(config.dlq_replay_batch, 50);
        assert_eq!(config.dlq_replay_max_attempts, 5);
        assert!(config.spool_dir.is_none());
        assert!(config.consumer_name.contains('-'));

        let config = WorkerConfig::from_lookup(lookup(&[
            ("DATABASE_URL", "postgres://u@localhost/db"),
            ("REDIS_URL", "redis://127.0.0.1:6380/0"),
            ("WORKER_GROUP", "g1"),
            ("WORKER_CONSUMER_NAME", "c1"),
            ("WORKER_BATCH_SIZE", "7"),
            ("WORKER_BLOCK_MS", "0"),
            ("WORKER_RETRY_MAX", "2"),
            ("WORKER_RECONCILE_SECONDS", "5"),
            ("WORKER_FX_CHECK_SECONDS", "3"),
            ("FX_HTTP_TIMEOUT_SECONDS", "4"),
            ("GATEWAY_SPOOL_DIR", "/tmp/spool"),
            ("WORKER_CONCURRENCY", "8"),
            ("WORKER_DLQ_REPLAY_ENABLED", "false"),
            ("WORKER_DLQ_REPLAY_INTERVAL_SECONDS", "15"),
            ("WORKER_DLQ_REPLAY_BATCH", "25"),
            ("WORKER_DLQ_REPLAY_MAX_ATTEMPTS", "7"),
        ]))
        .expect("config");
        assert_eq!(config.group, "g1");
        assert_eq!(config.consumer_name, "c1");
        assert_eq!(config.batch_size, 7);
        assert_eq!(config.block_ms, 0);
        assert_eq!(config.retry_max, 2);
        assert_eq!(config.reconcile_seconds, 5);
        assert_eq!(config.fx_check_seconds, 3);
        assert_eq!(config.fx_http_timeout_seconds, 4);
        assert_eq!(config.spool_dir, Some(PathBuf::from("/tmp/spool")));
        assert_eq!(config.worker_concurrency, 8);
        assert!(!config.dlq_replay_enabled);
        assert_eq!(config.dlq_replay_interval_seconds, 15);
        assert_eq!(config.dlq_replay_batch, 25);
        assert_eq!(config.dlq_replay_max_attempts, 7);
    }

    #[test]
    fn rejects_missing_and_invalid_values() {
        assert!(WorkerConfig::from_lookup(lookup(&[("REDIS_URL", "redis://x/0")])).is_err());
        assert!(WorkerConfig::from_lookup(lookup(&[
            ("DATABASE_URL", "postgres://u@localhost/db"),
            ("REDIS_URL", "redis://x/0"),
            ("WORKER_BATCH_SIZE", "0"),
        ]))
        .is_err());
        assert!(WorkerConfig::from_lookup(lookup(&[
            ("DATABASE_URL", "postgres://u@localhost/db"),
            ("REDIS_URL", "redis://x/0"),
            ("WORKER_RETRY_MAX", "0"),
        ]))
        .is_err());
    }
}
