use std::env;
use std::fmt;
use std::net::SocketAddr;
use std::str::FromStr;
use thiserror::Error;

pub const DEFAULT_SHUTDOWN_TIMEOUT_SECS: u64 = 25;
pub const DEFAULT_JWT_TTL_SECONDS: u64 = 28_800;
pub const MIN_JWT_SECRET_LEN: usize = 32;
pub const MIN_ADMIN_INITIAL_PASSWORD_LEN: usize = 8;
pub const MAX_ADMIN_INITIAL_USERNAME_LEN: usize = 64;
pub const DEFAULT_ADMIN_INITIAL_USERNAME: &str = "admin";
pub const DEFAULT_ADMIN_INITIAL_EMAIL: &str = "admin@model-ferry.local";
pub const DEFAULT_ADMIN_INITIAL_PASSWORD: &str = "model_ferry@123";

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
pub struct InitialAdmin {
    pub username: String,
    pub email: String,
    pub password: SecretString,
}

impl fmt::Debug for InitialAdmin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InitialAdmin")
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
    pub admin_initial: InitialAdmin,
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
        let admin_initial = InitialAdmin {
            username: parse_admin_initial_username(lookup("ADMIN_INITIAL_USERNAME"))?,
            email: parse_admin_initial_email(lookup("ADMIN_INITIAL_EMAIL"))?,
            password: parse_admin_initial_password(lookup("ADMIN_INITIAL_PASSWORD"))?,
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
            jwt_secret,
            jwt_ttl_seconds,
            admin_initial,
        })
    }

    pub fn admin_initial(&self) -> InitialAdmin {
        self.admin_initial.clone()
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

fn parse_admin_initial_username(value: Option<String>) -> Result<String, ConfigError> {
    let raw = value
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| DEFAULT_ADMIN_INITIAL_USERNAME.to_owned());
    let username = raw.trim();
    if username.is_empty() || username.chars().count() > MAX_ADMIN_INITIAL_USERNAME_LEN {
        return Err(ConfigError::Invalid {
            name: "ADMIN_INITIAL_USERNAME",
            reason: "must be non-empty and at most 64 characters after trimming",
        });
    }
    Ok(username.to_owned())
}

fn parse_admin_initial_email(value: Option<String>) -> Result<String, ConfigError> {
    let email = value
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| DEFAULT_ADMIN_INITIAL_EMAIL.to_owned());
    let valid = email.split_once('@').is_some_and(|(local, domain)| {
        !local.is_empty() && !domain.is_empty() && !email.chars().any(char::is_whitespace)
    });
    if !valid {
        return Err(ConfigError::Invalid {
            name: "ADMIN_INITIAL_EMAIL",
            reason: "must match ^\\S+@\\S+$",
        });
    }
    Ok(email)
}

fn parse_admin_initial_password(value: Option<String>) -> Result<SecretString, ConfigError> {
    let password = value
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| DEFAULT_ADMIN_INITIAL_PASSWORD.to_owned());
    if password.chars().count() < MIN_ADMIN_INITIAL_PASSWORD_LEN {
        return Err(ConfigError::Invalid {
            name: "ADMIN_INITIAL_PASSWORD",
            reason: "must be at least 8 characters",
        });
    }
    Ok(SecretString(password))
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
    fn jwt_configuration_is_validated() {
        let missing = load(&base_entries(None)).expect_err("JWT_SECRET is required");
        assert!(missing.to_string().contains("JWT_SECRET"));

        let short_secret = "x".repeat(MIN_JWT_SECRET_LEN - 1);
        let short = load(&base_entries(Some(&short_secret))).expect_err("short secret rejected");
        assert!(short.to_string().contains("JWT_SECRET"));

        let config = load(&base_entries(Some(JWT_SECRET_VALUE))).expect("defaults load");
        assert_eq!(config.jwt_ttl_seconds, DEFAULT_JWT_TTL_SECONDS);
        assert_eq!(config.jwt_secret.expose(), JWT_SECRET_VALUE);
        assert!(!format!("{config:?}").contains(JWT_SECRET_VALUE));

        let mut invalid_ttl = base_entries(Some(JWT_SECRET_VALUE));
        invalid_ttl.push(("JWT_TTL_SECONDS", "0".to_owned()));
        let ttl = load(&invalid_ttl).expect_err("zero ttl rejected");
        assert!(ttl.to_string().contains("JWT_TTL_SECONDS"));
    }

    #[test]
    fn initial_admin_configuration_defaults_overrides_and_rejects_invalid_values() {
        let config = load(&base_entries(Some(JWT_SECRET_VALUE))).expect("defaults load");
        let initial = config.admin_initial();
        assert_eq!(initial.username, DEFAULT_ADMIN_INITIAL_USERNAME);
        assert_eq!(initial.email, DEFAULT_ADMIN_INITIAL_EMAIL);
        assert_eq!(initial.password.expose(), DEFAULT_ADMIN_INITIAL_PASSWORD);
        let debug = format!("{config:?}");
        assert!(!debug.contains(DEFAULT_ADMIN_INITIAL_PASSWORD));
        assert!(debug.contains("<redacted>"));

        let mut legacy_seed = base_entries(Some(JWT_SECRET_VALUE));
        legacy_seed.push(("ADMIN_SEED_USERNAME", "legacy".to_owned()));
        legacy_seed.push(("ADMIN_SEED_EMAIL", "legacy@example.com".to_owned()));
        legacy_seed.push(("ADMIN_SEED_PASSWORD", "Legacy#2026Test".to_owned()));
        let config = load(&legacy_seed).expect("legacy seed variables are ignored");
        let initial = config.admin_initial();
        assert_eq!(initial.username, DEFAULT_ADMIN_INITIAL_USERNAME);
        assert_eq!(initial.email, DEFAULT_ADMIN_INITIAL_EMAIL);
        assert_eq!(initial.password.expose(), DEFAULT_ADMIN_INITIAL_PASSWORD);

        let custom_password = "Custom#2026Test";
        let mut overrides = base_entries(Some(JWT_SECRET_VALUE));
        overrides.push(("ADMIN_INITIAL_USERNAME", "  custom_admin  ".to_owned()));
        overrides.push(("ADMIN_INITIAL_EMAIL", "Custom.Admin@Example.COM".to_owned()));
        overrides.push(("ADMIN_INITIAL_PASSWORD", custom_password.to_owned()));
        let config = load(&overrides).expect("overrides load");
        let initial = config.admin_initial();
        assert_eq!(initial.username, "custom_admin");
        assert_eq!(initial.email, "Custom.Admin@Example.COM");
        assert_eq!(initial.password.expose(), custom_password);
        let debug = format!("{config:?}");
        assert!(!debug.contains(custom_password));
        assert!(!format!("{initial:?}").contains(custom_password));

        let mut partial = base_entries(Some(JWT_SECRET_VALUE));
        partial.push(("ADMIN_INITIAL_USERNAME", "ops_admin".to_owned()));
        let initial = load(&partial)
            .expect("partial override loads")
            .admin_initial();
        assert_eq!(initial.username, "ops_admin");
        assert_eq!(initial.email, DEFAULT_ADMIN_INITIAL_EMAIL);
        assert_eq!(initial.password.expose(), DEFAULT_ADMIN_INITIAL_PASSWORD);

        let invalid_cases = [
            ("ADMIN_INITIAL_USERNAME", "   "),
            (
                "ADMIN_INITIAL_USERNAME",
                "a-long-initial-administrator-name-exceeding-sixty-four-characters",
            ),
            ("ADMIN_INITIAL_EMAIL", "not-an-email"),
            ("ADMIN_INITIAL_EMAIL", "admin @example.com"),
            ("ADMIN_INITIAL_PASSWORD", "short"),
        ];
        for (name, value) in invalid_cases {
            let mut entries = base_entries(Some(JWT_SECRET_VALUE));
            entries.push((name, value.to_owned()));
            let error = load(&entries).expect_err("invalid initial admin configuration");
            assert!(error.to_string().contains(name), "{error}");
        }
    }
}
