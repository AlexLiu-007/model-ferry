use std::env;
use std::fmt;
use std::net::SocketAddr;
use std::str::FromStr;
use thiserror::Error;

pub const DEFAULT_SHUTDOWN_TIMEOUT_SECS: u64 = 25;
pub const DEFAULT_JWT_TTL_SECONDS: u64 = 28_800;
pub const MIN_JWT_SECRET_LEN: usize = 32;
pub const MIN_ADMIN_SEED_PASSWORD_LEN: usize = 8;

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

#[derive(Clone, PartialEq, Eq)]
pub struct SecretString(String);

impl SecretString {
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<redacted>")
    }
}

#[derive(Clone)]
pub struct AdminSeed {
    pub username: String,
    pub email: String,
    pub password: SecretString,
}

impl fmt::Debug for AdminSeed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AdminSeed")
            .field("username", &self.username)
            .field("email", &self.email)
            .field("password", &self.password)
            .finish()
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
    pub jwt_secret: SecretString,
    pub jwt_ttl_seconds: u64,
    pub admin_seed_username: Option<String>,
    pub admin_seed_email: Option<String>,
    pub admin_seed_password: Option<SecretString>,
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
        let jwt_secret = parse_jwt_secret(optional("JWT_SECRET"))?;
        let jwt_ttl_seconds = match optional("JWT_TTL_SECONDS") {
            None => DEFAULT_JWT_TTL_SECONDS,
            Some(value) => parse_positive_integer::<u64>("JWT_TTL_SECONDS", &value)?,
        };
        let admin_seed_username = optional("ADMIN_SEED_USERNAME");
        let admin_seed_email = optional("ADMIN_SEED_EMAIL");
        let admin_seed_password = lookup("ADMIN_SEED_PASSWORD")
            .filter(|value| !value.trim().is_empty())
            .map(SecretString);
        validate_admin_seed(
            admin_seed_username.as_deref(),
            admin_seed_email.as_deref(),
            admin_seed_password.as_ref(),
        )?;

        Ok(Self {
            app_env,
            http_addr,
            log_level,
            db_primary_url,
            db_replica_url,
            db_auto_migrate,
            db_max_conns,
            shutdown_timeout_secs,
            jwt_secret,
            jwt_ttl_seconds,
            admin_seed_username,
            admin_seed_email,
            admin_seed_password,
        })
    }

    pub fn admin_seed(&self) -> Option<AdminSeed> {
        let username = self.admin_seed_username.clone()?;
        let email = self.admin_seed_email.clone()?;
        let password = self.admin_seed_password.clone()?;
        Some(AdminSeed {
            username,
            email,
            password,
        })
    }
}

fn parse_jwt_secret(value: Option<String>) -> Result<SecretString, ConfigError> {
    let secret = value.ok_or(ConfigError::Missing("JWT_SECRET"))?;
    if secret.chars().count() < MIN_JWT_SECRET_LEN {
        return Err(ConfigError::Invalid {
            name: "JWT_SECRET",
            reason: "must be at least 32 characters",
        });
    }
    Ok(SecretString(secret))
}

fn validate_admin_seed(
    username: Option<&str>,
    email: Option<&str>,
    password: Option<&SecretString>,
) -> Result<(), ConfigError> {
    let configured = [username.is_some(), email.is_some(), password.is_some()];
    if configured.iter().all(|present| !present) {
        return Ok(());
    }
    if !configured.iter().all(|present| *present) {
        return Err(ConfigError::Invalid {
            name: "ADMIN_SEED_USERNAME",
            reason: "ADMIN_SEED_USERNAME, ADMIN_SEED_EMAIL and ADMIN_SEED_PASSWORD must be configured together",
        });
    }
    if password
        .is_some_and(|password| password.expose().chars().count() < MIN_ADMIN_SEED_PASSWORD_LEN)
    {
        return Err(ConfigError::Invalid {
            name: "ADMIN_SEED_PASSWORD",
            reason: "must be at least 8 characters",
        });
    }
    Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;

    const DATABASE_URL: &str = "postgres://user:secret@127.0.0.1:1/mf_primary";
    const JWT_SECRET_VALUE: &str = "test-only-jwt-secret-0123456789abcdef";

    fn base_entries(jwt_secret: Option<&str>) -> Vec<(&'static str, String)> {
        let mut entries = vec![("DB_PRIMARY_URL", DATABASE_URL.to_owned())];
        if let Some(secret) = jwt_secret {
            entries.push(("JWT_SECRET", secret.to_owned()));
        }
        entries
    }

    fn load(entries: &[(&'static str, String)]) -> Result<Config, ConfigError> {
        Config::from_lookup(|name| {
            entries
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| value.clone())
        })
    }

    #[test]
    fn jwt_and_seed_configuration_is_validated() {
        let missing = load(&base_entries(None)).expect_err("JWT_SECRET is required");
        assert!(missing.to_string().contains("JWT_SECRET"));

        let short_secret = "x".repeat(MIN_JWT_SECRET_LEN - 1);
        let short = load(&base_entries(Some(&short_secret))).expect_err("short secret rejected");
        assert!(short.to_string().contains("JWT_SECRET"));

        let config = load(&base_entries(Some(JWT_SECRET_VALUE))).expect("defaults load");
        assert_eq!(config.jwt_ttl_seconds, DEFAULT_JWT_TTL_SECONDS);
        assert_eq!(config.jwt_secret.expose(), JWT_SECRET_VALUE);
        assert!(config.admin_seed().is_none());

        let mut invalid_ttl = base_entries(Some(JWT_SECRET_VALUE));
        invalid_ttl.push(("JWT_TTL_SECONDS", "0".to_owned()));
        let ttl = load(&invalid_ttl).expect_err("zero ttl rejected");
        assert!(ttl.to_string().contains("JWT_TTL_SECONDS"));

        let mut partial_seed = base_entries(Some(JWT_SECRET_VALUE));
        partial_seed.push(("ADMIN_SEED_USERNAME", "admin".to_owned()));
        partial_seed.push(("ADMIN_SEED_EMAIL", "Admin@Example.com".to_owned()));
        let partial = load(&partial_seed).expect_err("partial seed rejected");
        for name in [
            "ADMIN_SEED_USERNAME",
            "ADMIN_SEED_EMAIL",
            "ADMIN_SEED_PASSWORD",
        ] {
            assert!(partial.to_string().contains(name));
        }

        let mut short_password = base_entries(Some(JWT_SECRET_VALUE));
        short_password.push(("ADMIN_SEED_USERNAME", "admin".to_owned()));
        short_password.push(("ADMIN_SEED_EMAIL", "Admin@Example.com".to_owned()));
        short_password.push(("ADMIN_SEED_PASSWORD", "short".to_owned()));
        let password_error = load(&short_password).expect_err("short seed password rejected");
        assert!(password_error.to_string().contains("ADMIN_SEED_PASSWORD"));

        let seed_password = "Admin#2026Test";
        let mut full_seed = base_entries(Some(JWT_SECRET_VALUE));
        full_seed.push(("ADMIN_SEED_USERNAME", "admin".to_owned()));
        full_seed.push(("ADMIN_SEED_EMAIL", "Admin@Example.com".to_owned()));
        full_seed.push(("ADMIN_SEED_PASSWORD", seed_password.to_owned()));
        let config = load(&full_seed).expect("full seed loads");
        let seed = config.admin_seed().expect("seed configured");
        assert_eq!(seed.username, "admin");
        assert_eq!(seed.email, "Admin@Example.com");
        assert_eq!(seed.password.expose(), seed_password);
        let debug = format!("{config:?}");
        assert!(!debug.contains(JWT_SECRET_VALUE));
        assert!(!debug.contains(seed_password));
        assert!(debug.contains("<redacted>"));
        assert!(!format!("{seed:?}").contains(seed_password));
    }
}
