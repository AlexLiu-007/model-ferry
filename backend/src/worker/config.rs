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
