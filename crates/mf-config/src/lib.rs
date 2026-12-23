use std::env;
use std::fmt;
use std::net::SocketAddr;
use std::str::FromStr;
use thiserror::Error;

pub const DEFAULT_SHUTDOWN_TIMEOUT_SECS: u64 = 25;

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

#[derive(Clone, PartialEq, Eq)]
pub struct SecretUrl(String);

impl SecretUrl {
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretUrl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<redacted>")
    }
}

#[derive(Debug, Clone)]
pub struct Config {
    pub app_env: String,
    pub http_addr: SocketAddr,
    pub log_level: String,
    pub db_primary_url: SecretUrl,
    pub db_replica_url: Option<SecretUrl>,
    pub db_auto_migrate: bool,
    pub db_max_conns: Option<u32>,
    pub shutdown_timeout_secs: u64,
}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|name| env::var(name).ok())
    }

    pub fn from_lookup<F>(lookup: F) -> Result<Self, ConfigError>
    where
        F: Fn(&str) -> Option<String>,
    {
        let optional = |name: &str| {
            lookup(name)
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty())
        };
        let required = |name: &'static str| {
            optional(name)
                .map(SecretUrl)
                .ok_or(ConfigError::Missing(name))
        };

        let app_env = optional("APP_ENV").unwrap_or_else(|| String::from("dev"));
        let http_addr_raw = optional("HTTP_ADDR").unwrap_or_else(|| String::from("0.0.0.0:8080"));
        let http_addr = http_addr_raw.parse().map_err(|_| ConfigError::Invalid {
            name: "HTTP_ADDR",
            reason: "expected host:port",
        })?;
        let log_level = optional("LOG_LEVEL").unwrap_or_else(|| String::from("info"));
        let db_primary_url = required("DB_PRIMARY_URL")?;
        let db_replica_url = optional("DB_REPLICA_URL").map(SecretUrl);
        let db_auto_migrate = match optional("DB_AUTO_MIGRATE") {
            None => true,
            Some(value) if value.eq_ignore_ascii_case("true") => true,
            Some(value) if value.eq_ignore_ascii_case("false") => false,
            Some(_) => {
                return Err(ConfigError::Invalid {
                    name: "DB_AUTO_MIGRATE",
                    reason: "expected true or false",
                })
            }
        };
        let db_max_conns = optional("DB_MAX_CONNS")
            .map(|value| parse_positive_integer::<u32>("DB_MAX_CONNS", &value))
            .transpose()?;
        let shutdown_timeout_secs = match optional("SHUTDOWN_TIMEOUT_SECS") {
            None => DEFAULT_SHUTDOWN_TIMEOUT_SECS,
            Some(value) => parse_positive_integer::<u64>("SHUTDOWN_TIMEOUT_SECS", &value)?,
        };

        Ok(Self {
            app_env,
            http_addr,
            log_level,
            db_primary_url,
            db_replica_url,
            db_auto_migrate,
            db_max_conns,
            shutdown_timeout_secs,
        })
    }
}

fn parse_positive_integer<T>(name: &'static str, value: &str) -> Result<T, ConfigError>
where
    T: FromStr + Default + PartialEq,
{
    let parsed: T = value.parse().map_err(|_| ConfigError::Invalid {
        name,
        reason: "expected a positive integer",
    })?;
    if parsed == T::default() {
        return Err(ConfigError::Invalid {
            name,
            reason: "must be greater than zero",
        });
    }
    Ok(parsed)
}
