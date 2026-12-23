use std::env;
use std::fmt;
use std::net::SocketAddr;
use thiserror::Error;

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
        let db_max_conns = match optional("DB_MAX_CONNS") {
            None => None,
            Some(value) => {
                let parsed: u32 = value.parse().map_err(|_| ConfigError::Invalid {
                    name: "DB_MAX_CONNS",
                    reason: "expected a positive integer",
                })?;
                if parsed == 0 {
                    return Err(ConfigError::Invalid {
                        name: "DB_MAX_CONNS",
                        reason: "must be greater than zero",
                    });
                }
                Some(parsed)
            }
        };

        Ok(Self {
            app_env,
            http_addr,
            log_level,
            db_primary_url,
            db_replica_url,
            db_auto_migrate,
            db_max_conns,
        })
    }
}
