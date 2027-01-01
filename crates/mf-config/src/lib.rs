use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use std::env;
use std::fmt;
use std::net::{IpAddr, SocketAddr};
use std::str::FromStr;
use thiserror::Error;

pub const DEFAULT_SHUTDOWN_TIMEOUT_SECS: u64 = 25;
pub const DEFAULT_JWT_TTL_SECONDS: u64 = 28_800;
pub const MIN_JWT_SECRET_LEN: usize = 32;
pub const MIN_ADMIN_INITIAL_PASSWORD_LEN: usize = 8;
pub const MAX_ADMIN_INITIAL_PASSWORD_BYTES: usize = 1024;
pub const MAX_ADMIN_INITIAL_USERNAME_LEN: usize = 64;
pub const DEFAULT_ADMIN_INITIAL_USERNAME: &str = "admin";
pub const DEFAULT_ADMIN_INITIAL_EMAIL: &str = "admin@model-ferry.local";
pub const DEFAULT_ADMIN_INITIAL_PASSWORD: &str = "model_ferry@123";
pub const DEFAULT_AUTH_LOGIN_KEY_ID: &str = "v1";
pub const CHANNEL_SECRET_KEY_BYTES: usize = 32;
pub const DEFAULT_CHANNEL_KEY_EXPIRY_REMIND_DAYS: u32 = 7;
pub const DEFAULT_CHANNEL_KEY_EXPIRY_SCAN_INTERVAL_SECS: u64 = 3_600;
pub const DEFAULT_PASSWORD_VALIDITY_DAYS: u32 = 30;
pub const DEFAULT_PASSWORD_REMINDER_DAYS: u32 = 5;
pub const DEFAULT_TEMPORARY_PASSWORD_LENGTH: u32 = 16;
pub const DEFAULT_LOGIN_MAX_FAILED_ATTEMPTS: u32 = 5;
pub const DEFAULT_LOGIN_LOCKOUT_SECONDS: u32 = 900;
pub const DEFAULT_PASSWORD_HISTORY_COUNT: u32 = 3;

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProxyCidr {
    base: IpAddr,
    prefix: u8,
}

impl ProxyCidr {
    pub fn parse(raw: &str) -> Option<Self> {
        let raw = raw.trim();
        let (address, prefix) = match raw.split_once('/') {
            Some((address, prefix)) => (address, prefix),
            None => (raw, ""),
        };
        let mut base: IpAddr = address.parse().ok()?;
        let max_prefix = match base {
            IpAddr::V4(_) => 32,
            IpAddr::V6(_) => 128,
        };
        let mut prefix = if prefix.is_empty() {
            max_prefix
        } else {
            prefix.parse::<u8>().ok()?
        };
        if prefix > max_prefix {
            return None;
        }
        if let IpAddr::V6(value) = base {
            if let Some(mapped) = value.to_ipv4_mapped() {
                if prefix >= 96 {
                    base = IpAddr::V4(mapped);
                    prefix -= 96;
                }
            }
        }
        Some(Self { base, prefix })
    }

    pub fn contains(&self, ip: IpAddr) -> bool {
        if self.matches(ip) {
            return true;
        }
        let normalized = normalize_ip(ip);
        normalized != ip && self.matches(normalized)
    }

    fn matches(&self, ip: IpAddr) -> bool {
        match (self.base, ip) {
            (IpAddr::V4(base), IpAddr::V4(candidate)) => {
                let mask = ipv4_mask(self.prefix);
                (u32::from(base) & mask) == (u32::from(candidate) & mask)
            }
            (IpAddr::V6(base), IpAddr::V6(candidate)) => {
                let mask = ipv6_mask(self.prefix);
                (u128::from(base) & mask) == (u128::from(candidate) & mask)
            }
            _ => false,
        }
    }
}

pub fn normalize_ip(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(value) => match value.to_ipv4_mapped() {
            Some(mapped) => IpAddr::V4(mapped),
            None => IpAddr::V6(value),
        },
        value => value,
    }
}

fn ipv4_mask(prefix: u8) -> u32 {
    if prefix == 0 {
        0
    } else {
        u32::MAX << (32 - prefix)
    }
}

fn ipv6_mask(prefix: u8) -> u128 {
    if prefix == 0 {
        0
    } else {
        u128::MAX << (128 - prefix)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrustedProxies {
    ranges: Vec<ProxyCidr>,
}

impl TrustedProxies {
    pub fn parse(raw: Option<&str>) -> Result<Self, ConfigError> {
        let Some(raw) = raw else {
            return Ok(Self::default());
        };
        let mut ranges = Vec::new();
        for entry in raw.split(',') {
            let entry = entry.trim();
            if entry.is_empty() {
                continue;
            }
            let range = ProxyCidr::parse(entry).ok_or(ConfigError::Invalid {
                name: "TRUSTED_PROXIES",
                reason: "expected comma-separated IP addresses or CIDR ranges",
            })?;
            ranges.push(range);
        }
        Ok(Self { ranges })
    }

    pub fn is_empty(&self) -> bool {
        self.ranges.is_empty()
    }

    pub fn is_trusted(&self, ip: IpAddr) -> bool {
        self.ranges.iter().any(|range| range.contains(ip))
    }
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SmtpTlsMode {
    #[default]
    StartTls,
    Tls,
    None,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SmtpConfig {
    pub host: String,
    pub port: u16,
    pub username: Option<String>,
    pub password: Option<SecretString>,
    pub from: String,
    pub tls: SmtpTlsMode,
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
    pub trusted_proxies: TrustedProxies,
    pub auth_login_private_key: Option<SecretString>,
    pub auth_login_key_id: String,
    pub admin_initial: InitialAdmin,
    pub portal_public_url: Option<String>,
    pub channel_secret_key: Option<SecretString>,
    pub smtp: Option<SmtpConfig>,
    pub channel_key_expiry_remind_days: u32,
    pub channel_key_expiry_scan_interval_secs: u64,
    pub password_validity_days: u32,
    pub password_reminder_days: u32,
    pub temporary_password_length: u32,
    pub login_max_failed_attempts: u32,
    pub login_lockout_seconds: u32,
    pub password_history_count: u32,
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
        let trusted_proxies = TrustedProxies::parse(optional("TRUSTED_PROXIES").as_deref())?;
        let auth_login_private_key =
            parse_auth_login_private_key(optional("AUTH_LOGIN_PRIVATE_KEY"), &app_env)?;
        let auth_login_key_id = parse_auth_login_key_id(optional("AUTH_LOGIN_KEY_ID"))?;
        let portal_public_url = parse_portal_public_url(optional("PORTAL_PUBLIC_URL"));
        let channel_secret_key =
            parse_channel_secret_key(optional("CHANNEL_SECRET_KEY"), &app_env)?;
        let smtp = parse_smtp_config(
            &app_env,
            optional("SMTP_HOST"),
            optional("SMTP_PORT"),
            optional("SMTP_USERNAME"),
            optional("SMTP_PASSWORD"),
            optional("SMTP_FROM"),
            optional("SMTP_TLS"),
        )?;
        let channel_key_expiry_remind_days = match optional("CHANNEL_KEY_EXPIRY_REMIND_DAYS") {
            None => DEFAULT_CHANNEL_KEY_EXPIRY_REMIND_DAYS,
            Some(value) => {
                parse_integer_in_range::<u32>("CHANNEL_KEY_EXPIRY_REMIND_DAYS", &value, 1, 365)?
            }
        };
        let channel_key_expiry_scan_interval_secs =
            match optional("CHANNEL_KEY_EXPIRY_SCAN_INTERVAL_SECS") {
                None => DEFAULT_CHANNEL_KEY_EXPIRY_SCAN_INTERVAL_SECS,
                Some(value) => parse_integer_in_range::<u64>(
                    "CHANNEL_KEY_EXPIRY_SCAN_INTERVAL_SECS",
                    &value,
                    30,
                    86_400,
                )?,
            };
        let bounded = |name: &'static str, default: u32, min: u32, max: u32| match optional(name) {
            None => Ok(default),
            Some(value) => parse_integer_in_range::<u32>(name, &value, min, max),
        };
        let password_validity_days = bounded(
            "PASSWORD_VALIDITY_DAYS",
            DEFAULT_PASSWORD_VALIDITY_DAYS,
            1,
            365,
        )?;
        let password_reminder_days = bounded(
            "PASSWORD_REMINDER_DAYS",
            DEFAULT_PASSWORD_REMINDER_DAYS,
            0,
            365,
        )?;
        let temporary_password_length = bounded(
            "TEMPORARY_PASSWORD_LENGTH",
            DEFAULT_TEMPORARY_PASSWORD_LENGTH,
            8,
            64,
        )?;
        let login_max_failed_attempts = bounded(
            "LOGIN_MAX_FAILED_ATTEMPTS",
            DEFAULT_LOGIN_MAX_FAILED_ATTEMPTS,
            1,
            100,
        )?;
        let login_lockout_seconds = bounded(
            "LOGIN_LOCKOUT_SECONDS",
            DEFAULT_LOGIN_LOCKOUT_SECONDS,
            0,
            86_400,
        )?;
        let password_history_count = bounded(
            "PASSWORD_HISTORY_COUNT",
            DEFAULT_PASSWORD_HISTORY_COUNT,
            0,
            20,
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
            trusted_proxies,
            auth_login_private_key,
            auth_login_key_id,
            admin_initial,
            portal_public_url,
            channel_secret_key,
            smtp,
            channel_key_expiry_remind_days,
            channel_key_expiry_scan_interval_secs,
            password_validity_days,
            password_reminder_days,
            temporary_password_length,
            login_max_failed_attempts,
            login_lockout_seconds,
            password_history_count,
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

fn parse_auth_login_private_key(
    value: Option<String>,
    app_env: &str,
) -> Result<Option<SecretString>, ConfigError> {
    let value = value.filter(|value| !value.trim().is_empty());
    if value.is_none() && !app_env.eq_ignore_ascii_case("dev") {
        return Err(ConfigError::Missing("AUTH_LOGIN_PRIVATE_KEY"));
    }
    Ok(value.map(SecretString))
}

fn parse_channel_secret_key(
    value: Option<String>,
    app_env: &str,
) -> Result<Option<SecretString>, ConfigError> {
    let Some(value) = value else {
        if app_env.eq_ignore_ascii_case("prod") {
            return Err(ConfigError::Missing("CHANNEL_SECRET_KEY"));
        }
        return Ok(None);
    };
    let valid = STANDARD
        .decode(&value)
        .is_ok_and(|bytes| bytes.len() == CHANNEL_SECRET_KEY_BYTES);
    if !valid {
        return Err(ConfigError::Invalid {
            name: "CHANNEL_SECRET_KEY",
            reason: "expected standard base64 encoding of 32 bytes",
        });
    }
    Ok(Some(SecretString(value)))
}

fn parse_portal_public_url(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim_end_matches('/').to_owned())
        .filter(|value| !value.is_empty())
}

fn parse_smtp_config(
    app_env: &str,
    host: Option<String>,
    port: Option<String>,
    username: Option<String>,
    password: Option<String>,
    from: Option<String>,
    tls: Option<String>,
) -> Result<Option<SmtpConfig>, ConfigError> {
    let Some(host) = host else {
        if app_env.eq_ignore_ascii_case("prod") {
            return Err(ConfigError::Missing("SMTP_HOST"));
        }
        if port.is_some()
            || username.is_some()
            || password.is_some()
            || from.is_some()
            || tls.is_some()
        {
            return Err(ConfigError::Invalid {
                name: "SMTP_HOST",
                reason: "required when other SMTP variables are configured",
            });
        }
        return Ok(None);
    };
    if host.len() > 255 || host.chars().any(char::is_whitespace) || host.contains('/') {
        return Err(ConfigError::Invalid {
            name: "SMTP_HOST",
            reason: "expected a hostname or IP address without scheme",
        });
    }
    let tls = match tls.as_deref() {
        None | Some("starttls") => SmtpTlsMode::StartTls,
        Some("tls") => SmtpTlsMode::Tls,
        Some("none") => SmtpTlsMode::None,
        Some(_) => {
            return Err(ConfigError::Invalid {
                name: "SMTP_TLS",
                reason: "expected starttls, tls or none",
            })
        }
    };
    let default_port = match tls {
        SmtpTlsMode::StartTls => 587,
        SmtpTlsMode::Tls => 465,
        SmtpTlsMode::None => 25,
    };
    let port = match port {
        None => default_port,
        Some(raw) => match raw.parse::<u16>() {
            Ok(port) if port > 0 => port,
            _ => {
                return Err(ConfigError::Invalid {
                    name: "SMTP_PORT",
                    reason: "expected a port between 1 and 65535",
                })
            }
        },
    };
    let from = from.ok_or(ConfigError::Missing("SMTP_FROM"))?;
    if !is_valid_email_address(&from) {
        return Err(ConfigError::Invalid {
            name: "SMTP_FROM",
            reason: "expected a plain email address",
        });
    }
    let (username, password) = match (username, password) {
        (None, None) => (None, None),
        (Some(username), Some(password)) => {
            if username.len() > 255 || username.chars().any(char::is_whitespace) {
                return Err(ConfigError::Invalid {
                    name: "SMTP_USERNAME",
                    reason: "expected at most 255 non-whitespace characters",
                });
            }
            (Some(username), Some(SecretString(password)))
        }
        _ => {
            return Err(ConfigError::Invalid {
                name: "SMTP_USERNAME",
                reason: "SMTP_USERNAME and SMTP_PASSWORD must be set together",
            })
        }
    };
    Ok(Some(SmtpConfig {
        host,
        port,
        username,
        password,
        from,
        tls,
    }))
}

fn is_valid_email_address(value: &str) -> bool {
    let length = value.chars().count();
    length > 0
        && length <= 254
        && !value.chars().any(char::is_whitespace)
        && value
            .split_once('@')
            .is_some_and(|(local, domain)| !local.is_empty() && !domain.is_empty())
}

fn parse_auth_login_key_id(value: Option<String>) -> Result<String, ConfigError> {
    let Some(value) = value else {
        return Ok(DEFAULT_AUTH_LOGIN_KEY_ID.to_owned());
    };
    let valid = !value.is_empty()
        && value.len() <= 64
        && value.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-')
        });
    if !valid {
        return Err(ConfigError::Invalid {
            name: "AUTH_LOGIN_KEY_ID",
            reason: "expected 1-64 characters of ASCII letters, digits, dot, underscore or dash",
        });
    }
    Ok(value)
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
    if password.len() > MAX_ADMIN_INITIAL_PASSWORD_BYTES {
        return Err(ConfigError::Invalid {
            name: "ADMIN_INITIAL_PASSWORD",
            reason: "must be at most 1024 bytes",
        });
    }
    Ok(SecretString(password))
}

fn parse_integer_in_range<T>(
    name: &'static str,
    value: &str,
    min: T,
    max: T,
) -> Result<T, ConfigError>
where
    T: FromStr + PartialOrd,
{
    let parsed: T = value.parse().map_err(|_| ConfigError::Invalid {
        name,
        reason: "expected an integer",
    })?;
    if parsed < min || parsed > max {
        return Err(ConfigError::Invalid {
            name,
            reason: "value is out of allowed range",
        });
    }
    Ok(parsed)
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
        assert_eq!(config.portal_public_url, None);
        assert!(!format!("{config:?}").contains(JWT_SECRET_VALUE));

        let mut portal = base_entries(Some(JWT_SECRET_VALUE));
        portal.push((
            "PORTAL_PUBLIC_URL",
            " https://portal.example.test/// ".to_owned(),
        ));
        let config = load(&portal).expect("portal public url loads");
        assert_eq!(
            config.portal_public_url.as_deref(),
            Some("https://portal.example.test")
        );

        let mut blank_portal = base_entries(Some(JWT_SECRET_VALUE));
        blank_portal.push(("PORTAL_PUBLIC_URL", "   ".to_owned()));
        let config = load(&blank_portal).expect("blank portal public url ignored");
        assert_eq!(config.portal_public_url, None);

        let mut invalid_ttl = base_entries(Some(JWT_SECRET_VALUE));
        invalid_ttl.push(("JWT_TTL_SECONDS", "0".to_owned()));
        let ttl = load(&invalid_ttl).expect_err("zero ttl rejected");
        assert!(ttl.to_string().contains("JWT_TTL_SECONDS"));
    }

    #[test]
    fn channel_secret_key_is_validated_and_required_in_prod() {
        assert!(load(&base_entries(Some(JWT_SECRET_VALUE)))
            .expect("dev config loads")
            .channel_secret_key
            .is_none());

        let encoded = STANDARD.encode([7u8; CHANNEL_SECRET_KEY_BYTES]);
        let mut explicit = base_entries(Some(JWT_SECRET_VALUE));
        explicit.push(("CHANNEL_SECRET_KEY", encoded.clone()));
        let config = load(&explicit).expect("explicit channel key loads");
        assert_eq!(
            config.channel_secret_key.as_ref().map(SecretString::expose),
            Some(encoded.as_str())
        );
        assert!(!format!("{config:?}").contains(&encoded));

        for invalid in [
            "not-base64!!".to_owned(),
            STANDARD.encode([0u8; CHANNEL_SECRET_KEY_BYTES - 1]),
            STANDARD.encode([0u8; CHANNEL_SECRET_KEY_BYTES + 1]),
        ] {
            let mut entries = base_entries(Some(JWT_SECRET_VALUE));
            entries.push(("CHANNEL_SECRET_KEY", invalid));
            let error = load(&entries).expect_err("invalid channel key rejected");
            assert!(error.to_string().contains("CHANNEL_SECRET_KEY"), "{error}");
        }

        let mut production = base_entries(Some(JWT_SECRET_VALUE));
        production.push(("APP_ENV", "prod".to_owned()));
        production.push(("SMTP_HOST", "smtp.example.test".to_owned()));
        production.push(("SMTP_FROM", "no-reply@example.test".to_owned()));
        production.push(("AUTH_LOGIN_PRIVATE_KEY", "c2VjcmV0".to_owned()));
        let error = load(&production).expect_err("production requires channel key");
        assert!(error.to_string().contains("CHANNEL_SECRET_KEY"), "{error}");

        production.push(("CHANNEL_SECRET_KEY", encoded));
        assert!(load(&production)
            .expect("production config with channel key")
            .channel_secret_key
            .is_some());
    }

    #[test]
    fn proxy_cidr_normalizes_ipv4_mapped_ranges() {
        let mapped_exact =
            ProxyCidr::parse("::ffff:127.0.0.1/128").expect("mapped loopback CIDR parses");
        assert!(mapped_exact.contains("127.0.0.1".parse().expect("ipv4 loopback")));
        assert!(mapped_exact.contains("::ffff:127.0.0.1".parse().expect("mapped loopback")));
        assert!(!mapped_exact.contains("127.0.0.2".parse().expect("other ipv4")));

        let mapped_range =
            ProxyCidr::parse("::ffff:10.0.0.0/104").expect("mapped /104 CIDR parses");
        assert!(mapped_range.contains("10.1.2.3".parse().expect("ipv4 in range")));
        assert!(mapped_range.contains("::ffff:10.1.2.3".parse().expect("mapped in range")));
        assert!(!mapped_range.contains("11.1.2.3".parse().expect("ipv4 outside range")));

        let ipv6_all = ProxyCidr::parse("::/0").expect("ipv6 default route parses");
        assert!(ipv6_all.contains("::ffff:127.0.0.1".parse().expect("mapped loopback")));
        assert!(ipv6_all.contains("::1".parse().expect("ipv6 loopback")));
        assert!(!ipv6_all.contains("127.0.0.1".parse().expect("ipv4 loopback")));

        assert!(ProxyCidr::parse("::ffff:127.0.0.1/129").is_none());
        assert!(ProxyCidr::parse("::ffff:127.0.0.1/95")
            .expect("prefix below mapped boundary stays IPv6")
            .contains("::ffff:127.0.0.1".parse().expect("mapped loopback")));
    }

    #[test]
    fn trusted_proxies_and_credential_key_configuration() {
        let mut entries = base_entries(Some(JWT_SECRET_VALUE));
        entries.push((
            "TRUSTED_PROXIES",
            "10.0.0.0/8, 127.0.0.1, ::1/128".to_owned(),
        ));
        let config = load(&entries).expect("trusted proxies load");
        assert!(config
            .trusted_proxies
            .is_trusted("10.1.2.3".parse().expect("ipv4")));
        assert!(config
            .trusted_proxies
            .is_trusted("127.0.0.1".parse().expect("loopback")));
        assert!(config
            .trusted_proxies
            .is_trusted("::1".parse().expect("ipv6 loopback")));
        assert!(!config
            .trusted_proxies
            .is_trusted("192.168.1.1".parse().expect("ipv4")));
        assert_eq!(config.auth_login_key_id, DEFAULT_AUTH_LOGIN_KEY_ID);
        assert!(config.auth_login_private_key.is_none());
        assert_eq!(config.portal_public_url, None);

        for invalid in ["not-an-ip", "10.0.0.0/33", "::1/129", "10.0.0.0/-1"] {
            let mut entries = base_entries(Some(JWT_SECRET_VALUE));
            entries.push(("TRUSTED_PROXIES", invalid.to_owned()));
            let error = load(&entries).expect_err("invalid trusted proxy");
            assert!(error.to_string().contains("TRUSTED_PROXIES"), "{error}");
        }

        let mut key_id = base_entries(Some(JWT_SECRET_VALUE));
        key_id.push(("AUTH_LOGIN_KEY_ID", "bad id".to_owned()));
        let error = load(&key_id).expect_err("invalid key id");
        assert!(error.to_string().contains("AUTH_LOGIN_KEY_ID"));

        let mut production = base_entries(Some(JWT_SECRET_VALUE));
        production.push(("APP_ENV", "prod".to_owned()));
        production.push(("SMTP_HOST", "smtp.example.test".to_owned()));
        production.push(("SMTP_FROM", "no-reply@example.test".to_owned()));
        let error = load(&production).expect_err("production requires private key");
        assert!(error.to_string().contains("AUTH_LOGIN_PRIVATE_KEY"));

        production.push(("AUTH_LOGIN_PRIVATE_KEY", "c2VjcmV0".to_owned()));
        production.push(("AUTH_LOGIN_KEY_ID", "v2".to_owned()));
        production.push((
            "CHANNEL_SECRET_KEY",
            STANDARD.encode([3u8; CHANNEL_SECRET_KEY_BYTES]),
        ));
        let config = load(&production).expect("production config with key");
        assert_eq!(config.auth_login_key_id, "v2");
        assert!(config.auth_login_private_key.is_some());
        let debug = format!("{config:?}");
        assert!(debug.contains("<redacted>"));
        assert!(!debug.contains("c2VjcmV0"));
    }

    #[test]
    fn smtp_configuration_defaults_and_rejects_invalid_values() {
        let config = load(&base_entries(Some(JWT_SECRET_VALUE))).expect("dev smtp optional");
        assert!(config.smtp.is_none());

        let mut entries = base_entries(Some(JWT_SECRET_VALUE));
        entries.push(("SMTP_HOST", "smtp.example.test".to_owned()));
        entries.push(("SMTP_FROM", "no-reply@example.test".to_owned()));
        entries.push(("SMTP_USERNAME", "mailer".to_owned()));
        entries.push(("SMTP_PASSWORD", "smtp-secret".to_owned()));
        let config = load(&entries).expect("smtp config loads");
        let smtp = config.smtp.as_ref().expect("smtp configured");
        assert_eq!(smtp.host, "smtp.example.test");
        assert_eq!(smtp.port, 587);
        assert_eq!(smtp.tls, SmtpTlsMode::StartTls);
        assert_eq!(smtp.username.as_deref(), Some("mailer"));
        assert_eq!(
            smtp.password.as_ref().map(SecretString::expose),
            Some("smtp-secret")
        );
        assert!(!format!("{config:?}").contains("smtp-secret"));
        assert!(format!("{config:?}").contains("<redacted>"));

        let mut tls = base_entries(Some(JWT_SECRET_VALUE));
        tls.push(("SMTP_HOST", "smtp.example.test".to_owned()));
        tls.push(("SMTP_FROM", "no-reply@example.test".to_owned()));
        tls.push(("SMTP_TLS", "tls".to_owned()));
        let smtp = load(&tls)
            .expect("implicit tls config loads")
            .smtp
            .expect("smtp configured");
        assert_eq!(smtp.port, 465);
        assert_eq!(smtp.tls, SmtpTlsMode::Tls);

        let mut invalid = base_entries(Some(JWT_SECRET_VALUE));
        invalid.push(("SMTP_HOST", "smtp.example.test".to_owned()));
        invalid.push(("SMTP_FROM", "not-an-email".to_owned()));
        assert!(load(&invalid)
            .expect_err("invalid from rejected")
            .to_string()
            .contains("SMTP_FROM"));

        let mut missing_host = base_entries(Some(JWT_SECRET_VALUE));
        missing_host.push(("SMTP_FROM", "no-reply@example.test".to_owned()));
        assert!(load(&missing_host)
            .expect_err("orphan smtp variables rejected")
            .to_string()
            .contains("SMTP_HOST"));

        let mut invalid_port = base_entries(Some(JWT_SECRET_VALUE));
        invalid_port.push(("SMTP_HOST", "smtp.example.test".to_owned()));
        invalid_port.push(("SMTP_FROM", "no-reply@example.test".to_owned()));
        invalid_port.push(("SMTP_PORT", "0".to_owned()));
        assert!(load(&invalid_port)
            .expect_err("invalid port rejected")
            .to_string()
            .contains("SMTP_PORT"));

        let mut invalid_tls = base_entries(Some(JWT_SECRET_VALUE));
        invalid_tls.push(("SMTP_HOST", "smtp.example.test".to_owned()));
        invalid_tls.push(("SMTP_FROM", "no-reply@example.test".to_owned()));
        invalid_tls.push(("SMTP_TLS", "ssl".to_owned()));
        assert!(load(&invalid_tls)
            .expect_err("invalid tls rejected")
            .to_string()
            .contains("SMTP_TLS"));

        let mut partial_auth = base_entries(Some(JWT_SECRET_VALUE));
        partial_auth.push(("SMTP_HOST", "smtp.example.test".to_owned()));
        partial_auth.push(("SMTP_FROM", "no-reply@example.test".to_owned()));
        partial_auth.push(("SMTP_USERNAME", "mailer".to_owned()));
        assert!(load(&partial_auth)
            .expect_err("partial auth rejected")
            .to_string()
            .contains("SMTP_USERNAME"));

        let mut production = base_entries(Some(JWT_SECRET_VALUE));
        production.push(("APP_ENV", "prod".to_owned()));
        production.push(("AUTH_LOGIN_PRIVATE_KEY", "c2VjcmV0".to_owned()));
        production.push((
            "CHANNEL_SECRET_KEY",
            STANDARD.encode([3u8; CHANNEL_SECRET_KEY_BYTES]),
        ));
        assert!(load(&production)
            .expect_err("production requires smtp")
            .to_string()
            .contains("SMTP_HOST"));
    }

    #[test]
    fn channel_key_expiry_configuration_defaults_bounds_and_rejects_invalid_values() {
        let config = load(&base_entries(Some(JWT_SECRET_VALUE))).expect("defaults load");
        assert_eq!(
            config.channel_key_expiry_remind_days,
            DEFAULT_CHANNEL_KEY_EXPIRY_REMIND_DAYS
        );
        assert_eq!(
            config.channel_key_expiry_scan_interval_secs,
            DEFAULT_CHANNEL_KEY_EXPIRY_SCAN_INTERVAL_SECS
        );

        for (days, interval) in [("1", "30"), ("365", "86400")] {
            let mut entries = base_entries(Some(JWT_SECRET_VALUE));
            entries.push(("CHANNEL_KEY_EXPIRY_REMIND_DAYS", days.to_owned()));
            entries.push(("CHANNEL_KEY_EXPIRY_SCAN_INTERVAL_SECS", interval.to_owned()));
            let config = load(&entries).expect("boundary values load");
            assert_eq!(config.channel_key_expiry_remind_days.to_string(), days);
            assert_eq!(
                config.channel_key_expiry_scan_interval_secs.to_string(),
                interval
            );
        }

        for (name, value) in [
            ("CHANNEL_KEY_EXPIRY_REMIND_DAYS", "0"),
            ("CHANNEL_KEY_EXPIRY_REMIND_DAYS", "366"),
            ("CHANNEL_KEY_EXPIRY_REMIND_DAYS", "abc"),
            ("CHANNEL_KEY_EXPIRY_SCAN_INTERVAL_SECS", "29"),
            ("CHANNEL_KEY_EXPIRY_SCAN_INTERVAL_SECS", "86401"),
            ("CHANNEL_KEY_EXPIRY_SCAN_INTERVAL_SECS", "abc"),
        ] {
            let mut entries = base_entries(Some(JWT_SECRET_VALUE));
            entries.push((name, value.to_owned()));
            let error = load(&entries).expect_err("invalid expiry configuration rejected");
            assert!(error.to_string().contains(name), "{error}");
        }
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

        let mut too_long_password = base_entries(Some(JWT_SECRET_VALUE));
        too_long_password.push((
            "ADMIN_INITIAL_PASSWORD",
            "a".repeat(MAX_ADMIN_INITIAL_PASSWORD_BYTES + 1),
        ));
        let error = load(&too_long_password).expect_err("oversized initial password rejected");
        assert!(
            error.to_string().contains("ADMIN_INITIAL_PASSWORD"),
            "{error}"
        );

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
