//! 网关运行配置（全部来自环境变量）。

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use mf_config::TrustedProxies;
use std::net::IpAddr;
use std::path::PathBuf;
use std::time::Duration;
use thiserror::Error;

pub const DEFAULT_BIND_ADDR: &str = "0.0.0.0:8090";
pub const DEFAULT_MAX_ATTEMPTS: usize = 3;
pub const DEFAULT_SNAPSHOT_POLL_SECS: u64 = 10;
pub const DEFAULT_HEARTBEAT_SECS: u64 = 15;
pub const DEFAULT_RESERVE_TTL_SECS: u64 = 900;
/// 热键 TTL 默认覆盖默认上游超时（120s）+ 余量；即使被缩短，ledger 结算/退款仍按传入 R/A 正确执行。
pub const DEFAULT_HOT_KEY_TTL_SECS: u64 = 300;
pub const DEFAULT_UPSTREAM_TIMEOUT_SECS: u64 = 120;
pub const DEFAULT_UPSTREAM_CONNECT_TIMEOUT_SECS: u64 = 5;
pub const DEFAULT_SPOOL_DIR: &str = "./gateway-spool";
/// 0 表示不主动裁剪 usage stream（产生端裁剪会误删尚未消费/待重投的事件）。
pub const DEFAULT_USAGE_STREAM_MAXLEN: u64 = 0;
pub const DEFAULT_STREAM_IDLE_TIMEOUT_SECS: u64 = 60;
pub const DEFAULT_STREAM_MAX_DURATION_SECS: u64 = 1800;
pub const DEFAULT_REDIS_TIMEOUT_MS: u64 = 2000;
pub const DEFAULT_MAX_CONCURRENT_REQUESTS: u64 = 256;
pub const DEFAULT_QUEUE_TIMEOUT_MS: u64 = 5000;
pub const DEFAULT_CHANNEL_COOLDOWN_SECS: u64 = 30;
pub const DEFAULT_DB_MAX_CONNECTIONS: u64 = 5;
pub const DEFAULT_DB_ACQUIRE_TIMEOUT_SECS: u64 = 5;
pub const DEFAULT_DB_IDLE_TIMEOUT_SECS: u64 = 120;
pub const DEFAULT_DB_MAX_LIFETIME_SECS: u64 = 900;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("missing required environment variable: {0}")]
    Missing(&'static str),
    #[error("invalid value for environment variable {name}: {reason}")]
    Invalid {
        name: &'static str,
        reason: &'static str,
    },
}

#[derive(Clone, Debug)]
pub struct GatewayConfig {
    pub bind_addr: String,
    pub database_url: Option<String>,
    pub redis_url: String,
    pub channel_secret_key: [u8; 32],
    pub internal_url: Option<String>,
    pub internal_token: Option<String>,
    pub node_id: String,
    pub max_attempts: usize,
    pub strict_mode: bool,
    pub spool_dir: PathBuf,
    pub usage_stream_maxlen: u64,
    pub snapshot_poll_interval: Duration,
    pub heartbeat_interval: Duration,
    pub reserve_ttl_secs: u64,
    pub hot_key_ttl_secs: u64,
    pub upstream_timeout: Duration,
    pub upstream_connect_timeout: Duration,
    pub trusted_proxies: TrustedProxies,
    pub metrics_token: Option<String>,
    pub stream_idle_timeout: Duration,
    pub stream_max_duration: Duration,
    pub redis_timeout_ms: u64,
    pub max_concurrent_requests: usize,
    pub queue_timeout_ms: u64,
    pub channel_cooldown: Duration,
    pub db_max_connections: u32,
    pub db_acquire_timeout: Duration,
    pub db_idle_timeout: Duration,
    pub db_max_lifetime: Duration,
}

fn env_opt(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn parse_bool(name: &'static str, default: bool) -> Result<bool, ConfigError> {
    match env_opt(name) {
        None => Ok(default),
        Some(raw) => match raw.to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => Ok(true),
            "0" | "false" | "no" | "off" => Ok(false),
            _ => Err(ConfigError::Invalid {
                name,
                reason: "expected boolean",
            }),
        },
    }
}

fn parse_u64(name: &'static str, default: u64) -> Result<u64, ConfigError> {
    match env_opt(name) {
        None => Ok(default),
        Some(raw) => raw.parse::<u64>().map_err(|_| ConfigError::Invalid {
            name,
            reason: "expected non-negative integer",
        }),
    }
}

/// 解析 `CHANNEL_SECRET_KEY`：支持 base64（32 字节，backend 约定）、64 位 hex 或 32 字符原始串。
pub fn parse_channel_secret_key(raw: &str) -> Result<[u8; 32], ConfigError> {
    let raw = raw.trim();
    if let Ok(bytes) = STANDARD.decode(raw) {
        if let Ok(key) = <[u8; 32]>::try_from(bytes.as_slice()) {
            return Ok(key);
        }
    }
    let hex = raw.strip_prefix("0x").unwrap_or(raw);
    if hex.len() == 64 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        let mut key = [0u8; 32];
        for (index, chunk) in hex.as_bytes().chunks(2).enumerate() {
            let text = std::str::from_utf8(chunk).map_err(|_| ConfigError::Invalid {
                name: "CHANNEL_SECRET_KEY",
                reason: "invalid hex",
            })?;
            key[index] = u8::from_str_radix(text, 16).map_err(|_| ConfigError::Invalid {
                name: "CHANNEL_SECRET_KEY",
                reason: "invalid hex",
            })?;
        }
        return Ok(key);
    }
    let bytes = raw.as_bytes();
    if bytes.len() == 32 {
        let mut key = [0u8; 32];
        key.copy_from_slice(bytes);
        return Ok(key);
    }
    Err(ConfigError::Invalid {
        name: "CHANNEL_SECRET_KEY",
        reason: "expected base64/hex encoded 32 bytes",
    })
}

fn default_node_id() -> String {
    let hostname = std::env::var("HOSTNAME")
        .or_else(|_| std::env::var("COMPUTERNAME"))
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "gateway".to_owned());
    format!("{hostname}-{}", std::process::id())
}

impl GatewayConfig {
    pub fn from_env() -> Result<Self, ConfigError> {
        let bind_addr =
            env_opt("GATEWAY_BIND_ADDR").unwrap_or_else(|| DEFAULT_BIND_ADDR.to_owned());
        if bind_addr.parse::<std::net::SocketAddr>().is_err()
            && bind_addr.rsplit_once(':').map(|(host, port)| {
                port.parse::<u16>().is_ok()
                    && (host == "localhost" || host.parse::<IpAddr>().is_ok())
            }) != Some(true)
        {
            return Err(ConfigError::Invalid {
                name: "GATEWAY_BIND_ADDR",
                reason: "expected host:port",
            });
        }
        let database_url = env_opt("DATABASE_URL");
        let redis_url =
            env_opt("REDIS_URL").unwrap_or_else(|| "redis://127.0.0.1:6379/0".to_owned());
        let channel_secret_raw =
            env_opt("CHANNEL_SECRET_KEY").ok_or(ConfigError::Missing("CHANNEL_SECRET_KEY"))?;
        let channel_secret_key = parse_channel_secret_key(&channel_secret_raw)?;
        let internal_url =
            env_opt("GATEWAY_INTERNAL_URL").map(|url| url.trim_end_matches('/').to_owned());
        let internal_token = env_opt("GATEWAY_INTERNAL_TOKEN");
        let node_id = env_opt("GATEWAY_NODE_ID").unwrap_or_else(default_node_id);
        let max_attempts = parse_u64("GATEWAY_MAX_ATTEMPTS", DEFAULT_MAX_ATTEMPTS as u64)?;
        if max_attempts == 0 || max_attempts > 20 {
            return Err(ConfigError::Invalid {
                name: "GATEWAY_MAX_ATTEMPTS",
                reason: "expected 1..=20",
            });
        }
        let strict_mode = parse_bool("GATEWAY_STRICT_MODE", true)?;
        let spool_dir = env_opt("GATEWAY_SPOOL_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(DEFAULT_SPOOL_DIR));
        let usage_stream_maxlen =
            parse_u64("GATEWAY_USAGE_STREAM_MAXLEN", DEFAULT_USAGE_STREAM_MAXLEN)?;
        let snapshot_poll_interval = Duration::from_secs(parse_u64(
            "GATEWAY_SNAPSHOT_POLL_SECONDS",
            DEFAULT_SNAPSHOT_POLL_SECS,
        )?);
        let heartbeat_interval = Duration::from_secs(parse_u64(
            "GATEWAY_HEARTBEAT_SECONDS",
            DEFAULT_HEARTBEAT_SECS,
        )?);
        let reserve_ttl_secs = parse_u64("GATEWAY_RESERVE_TTL_SECONDS", DEFAULT_RESERVE_TTL_SECS)?;
        let hot_key_ttl_secs = parse_u64("GATEWAY_HOT_KEY_TTL_SECONDS", DEFAULT_HOT_KEY_TTL_SECS)?;
        let upstream_timeout = Duration::from_secs(parse_u64(
            "GATEWAY_UPSTREAM_TIMEOUT_SECONDS",
            DEFAULT_UPSTREAM_TIMEOUT_SECS,
        )?);
        let upstream_connect_timeout = Duration::from_secs(parse_u64(
            "GATEWAY_UPSTREAM_CONNECT_TIMEOUT_SECONDS",
            DEFAULT_UPSTREAM_CONNECT_TIMEOUT_SECS,
        )?);
        let trusted_raw = env_opt("GATEWAY_TRUSTED_PROXIES").or_else(|| env_opt("TRUSTED_PROXIES"));
        let trusted_proxies =
            TrustedProxies::parse(trusted_raw.as_deref()).map_err(|_| ConfigError::Invalid {
                name: "TRUSTED_PROXIES",
                reason: "expected comma-separated IP addresses or CIDR ranges",
            })?;
        let metrics_token = env_opt("GATEWAY_METRICS_TOKEN");
        let stream_idle_timeout = Duration::from_secs(parse_u64(
            "GATEWAY_STREAM_IDLE_TIMEOUT_SECONDS",
            DEFAULT_STREAM_IDLE_TIMEOUT_SECS,
        )?);
        let stream_max_duration = Duration::from_secs(parse_u64(
            "GATEWAY_STREAM_MAX_DURATION_SECONDS",
            DEFAULT_STREAM_MAX_DURATION_SECS,
        )?);
        let redis_timeout_ms = parse_u64("GATEWAY_REDIS_TIMEOUT_MS", DEFAULT_REDIS_TIMEOUT_MS)?;
        let max_concurrent_requests = parse_u64(
            "GATEWAY_MAX_CONCURRENT_REQUESTS",
            DEFAULT_MAX_CONCURRENT_REQUESTS,
        )?;
        let queue_timeout_ms = parse_u64("GATEWAY_QUEUE_TIMEOUT_MS", DEFAULT_QUEUE_TIMEOUT_MS)?;
        let channel_cooldown = Duration::from_secs(parse_u64(
            "GATEWAY_CHANNEL_COOLDOWN_SECONDS",
            DEFAULT_CHANNEL_COOLDOWN_SECS,
        )?);
        let db_max_connections =
            parse_u64("GATEWAY_DB_MAX_CONNECTIONS", DEFAULT_DB_MAX_CONNECTIONS)?;
        if db_max_connections == 0 || db_max_connections > 100 {
            return Err(ConfigError::Invalid {
                name: "GATEWAY_DB_MAX_CONNECTIONS",
                reason: "expected 1..=100",
            });
        }
        let db_acquire_timeout = Duration::from_secs(parse_u64(
            "GATEWAY_DB_ACQUIRE_TIMEOUT_SECONDS",
            DEFAULT_DB_ACQUIRE_TIMEOUT_SECS,
        )?);
        let db_idle_timeout = Duration::from_secs(parse_u64(
            "GATEWAY_DB_IDLE_TIMEOUT_SECONDS",
            DEFAULT_DB_IDLE_TIMEOUT_SECS,
        )?);
        let db_max_lifetime = Duration::from_secs(parse_u64(
            "GATEWAY_DB_MAX_LIFETIME_SECONDS",
            DEFAULT_DB_MAX_LIFETIME_SECS,
        )?);
        Ok(Self {
            bind_addr,
            database_url,
            redis_url,
            channel_secret_key,
            internal_url,
            internal_token,
            node_id,
            max_attempts: max_attempts as usize,
            strict_mode,
            spool_dir,
            usage_stream_maxlen,
            snapshot_poll_interval,
            heartbeat_interval,
            reserve_ttl_secs,
            hot_key_ttl_secs,
            upstream_timeout,
            upstream_connect_timeout,
            trusted_proxies,
            metrics_token,
            stream_idle_timeout,
            stream_max_duration,
            redis_timeout_ms,
            max_concurrent_requests: max_concurrent_requests as usize,
            queue_timeout_ms,
            channel_cooldown,
            db_max_connections: db_max_connections as u32,
            db_acquire_timeout,
            db_idle_timeout,
            db_max_lifetime,
        })
    }

    /// 测试用构造器：给定最小字段，其余取默认。
    pub fn for_tests(redis_url: String, channel_secret_key: [u8; 32]) -> Self {
        Self {
            bind_addr: "127.0.0.1:0".to_owned(),
            database_url: None,
            redis_url,
            channel_secret_key,
            internal_url: None,
            internal_token: None,
            node_id: "test-node".to_owned(),
            max_attempts: DEFAULT_MAX_ATTEMPTS,
            strict_mode: true,
            spool_dir: std::env::temp_dir()
                .join(format!("mf-gateway-spool-{}", uuid::Uuid::new_v4())),
            usage_stream_maxlen: DEFAULT_USAGE_STREAM_MAXLEN,
            snapshot_poll_interval: Duration::from_secs(DEFAULT_SNAPSHOT_POLL_SECS),
            heartbeat_interval: Duration::from_secs(DEFAULT_HEARTBEAT_SECS),
            reserve_ttl_secs: DEFAULT_RESERVE_TTL_SECS,
            hot_key_ttl_secs: DEFAULT_HOT_KEY_TTL_SECS,
            upstream_timeout: Duration::from_secs(DEFAULT_UPSTREAM_TIMEOUT_SECS),
            upstream_connect_timeout: Duration::from_millis(500),
            trusted_proxies: TrustedProxies::default(),
            metrics_token: None,
            stream_idle_timeout: Duration::from_secs(DEFAULT_STREAM_IDLE_TIMEOUT_SECS),
            stream_max_duration: Duration::from_secs(DEFAULT_STREAM_MAX_DURATION_SECS),
            redis_timeout_ms: DEFAULT_REDIS_TIMEOUT_MS,
            max_concurrent_requests: DEFAULT_MAX_CONCURRENT_REQUESTS as usize,
            queue_timeout_ms: DEFAULT_QUEUE_TIMEOUT_MS,
            channel_cooldown: Duration::from_secs(DEFAULT_CHANNEL_COOLDOWN_SECS),
            db_max_connections: DEFAULT_DB_MAX_CONNECTIONS as u32,
            db_acquire_timeout: Duration::from_secs(DEFAULT_DB_ACQUIRE_TIMEOUT_SECS),
            db_idle_timeout: Duration::from_secs(DEFAULT_DB_IDLE_TIMEOUT_SECS),
            db_max_lifetime: Duration::from_secs(DEFAULT_DB_MAX_LIFETIME_SECS),
        }
    }
}
