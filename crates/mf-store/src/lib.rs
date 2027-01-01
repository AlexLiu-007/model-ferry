use sqlx::postgres::{PgConnectOptions, PgPool, PgPoolOptions};
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use thiserror::Error;

pub const MIGRATION_LOCK_KEY: i64 = 0x4D46_4D49_4752_0001;

const DEFAULT_ACQUIRE_TIMEOUT_SECS: u64 = 5;
const DEFAULT_IDLE_TIMEOUT_SECS: u64 = 120;
const DEFAULT_MAX_LIFETIME_SECS: u64 = 900;
const DEFAULT_MAX_CONNECTIONS: u32 = 10;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("invalid database url: {0}")]
    InvalidUrl(#[source] sqlx::Error),
    #[error("database operation failed: {0}")]
    Database(#[source] sqlx::Error),
    #[error("database migration failed: {0}")]
    Migration(#[source] sqlx::migrate::MigrateError),
    #[error("database migration failed: {source}; {state}")]
    MigrationFailed {
        #[source]
        source: sqlx::migrate::MigrateError,
        state: String,
    },
    #[error("database migration verification failed: {0}")]
    MigrationVerification(String),
    #[error("database health check timed out")]
    Timeout,
}

#[derive(Clone)]
pub struct DbPools {
    writer: PgPool,
    reader: PgPool,
    replica_configured: bool,
    fallback_warned: Arc<AtomicBool>,
}

impl DbPools {
    pub fn connect(
        primary_url: &str,
        replica_url: Option<&str>,
        max_conns: Option<u32>,
    ) -> Result<Self, StoreError> {
        let writer_options =
            PgConnectOptions::from_str(primary_url).map_err(StoreError::InvalidUrl)?;
        let writer = build_pool(writer_options, max_conns);
        let replica_url = replica_url.filter(|url| !url.trim().is_empty());
        let (reader, replica_configured) = match replica_url {
            Some(url) => {
                let reader_options =
                    PgConnectOptions::from_str(url).map_err(StoreError::InvalidUrl)?;
                (build_pool(reader_options, max_conns), true)
            }
            None => (writer.clone(), false),
        };

        if !replica_configured {
            tracing::warn!("DB_REPLICA_URL is not configured; reader pool falls back to primary");
        }

        Ok(Self {
            writer,
            reader,
            replica_configured,
            fallback_warned: Arc::new(AtomicBool::new(!replica_configured)),
        })
    }

    pub fn writer(&self) -> &PgPool {
        &self.writer
    }

    pub fn reader(&self) -> &PgPool {
        if !self.replica_configured && !self.fallback_warned.swap(true, Ordering::Relaxed) {
            tracing::warn!("DB_REPLICA_URL is not configured; reader pool falls back to primary");
        }
        &self.reader
    }

    pub async fn health_check(&self, timeout: Duration) -> Result<(), StoreError> {
        if self.replica_configured {
            let (primary, replica) = tokio::join!(
                check_pool(&self.writer, timeout),
                check_pool(&self.reader, timeout)
            );
            primary?;
            replica?;
            Ok(())
        } else {
            check_pool(&self.writer, timeout).await
        }
    }
}

fn env_seconds(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(default)
}

fn build_pool(options: PgConnectOptions, max_conns: Option<u32>) -> PgPool {
    let configured_max = max_conns
        .or_else(|| {
            std::env::var("DB_MAX_CONNECTIONS")
                .ok()
                .and_then(|value| value.trim().parse::<u32>().ok())
                .filter(|value| *value > 0)
        })
        .unwrap_or(DEFAULT_MAX_CONNECTIONS);
    PgPoolOptions::new()
        .max_connections(configured_max)
        .acquire_timeout(Duration::from_secs(env_seconds(
            "DB_ACQUIRE_TIMEOUT_SECONDS",
            DEFAULT_ACQUIRE_TIMEOUT_SECS,
        )))
        .idle_timeout(Some(Duration::from_secs(env_seconds(
            "DB_IDLE_TIMEOUT_SECONDS",
            DEFAULT_IDLE_TIMEOUT_SECS,
        ))))
        .max_lifetime(Some(Duration::from_secs(env_seconds(
            "DB_MAX_LIFETIME_SECONDS",
            DEFAULT_MAX_LIFETIME_SECS,
        ))))
        .connect_lazy_with(options)
}

async fn check_pool(pool: &PgPool, timeout: Duration) -> Result<(), StoreError> {
    match tokio::time::timeout(
        timeout,
        sqlx::query_scalar::<_, i32>("SELECT 1").fetch_one(pool),
    )
    .await
    {
        Ok(Ok(_)) => Ok(()),
        Ok(Err(err)) => Err(StoreError::Database(err)),
        Err(_) => Err(StoreError::Timeout),
    }
}

pub async fn run_migrations(pool: &PgPool) -> Result<(), StoreError> {
    let mut connection = pool.acquire().await.map_err(StoreError::Database)?;
    sqlx::query("SELECT pg_advisory_lock($1)")
        .bind(MIGRATION_LOCK_KEY)
        .execute(&mut *connection)
        .await
        .map_err(StoreError::Database)?;
    let result = apply_and_verify_migrations(&mut connection).await;
    let unlock = sqlx::query("SELECT pg_advisory_unlock($1)")
        .bind(MIGRATION_LOCK_KEY)
        .execute(&mut *connection)
        .await;
    match result {
        Ok(()) => {
            unlock.map_err(StoreError::Database)?;
            Ok(())
        }
        Err(err) => {
            if let Err(unlock_err) = unlock {
                tracing::warn!(
                    error = %mf_obs::redact_credentials(&unlock_err.to_string()),
                    "failed to release migration advisory lock"
                );
            }
            Err(err)
        }
    }
}

async fn apply_and_verify_migrations(
    connection: &mut sqlx::PgConnection,
) -> Result<(), StoreError> {
    let migrator = sqlx::migrate!("../../backend/migrations");
    let embedded: Vec<i64> = migrator.iter().map(|migration| migration.version).collect();
    if let Err(err) = migrator.run(&mut *connection).await {
        if !matches!(err, sqlx::migrate::MigrateError::VersionMissing(_)) {
            let state = match load_migration_records(&mut *connection).await {
                Ok(records) => migration_state_detail(&embedded, &records),
                Err(error) => format!("applied versions unavailable: {error}"),
            };
            return Err(StoreError::MigrationFailed { source: err, state });
        }
    }
    let records = load_migration_records(&mut *connection).await?;
    verify_migration_state(&embedded, &records).map_err(StoreError::MigrationVerification)?;
    let applied: Vec<i64> = records
        .iter()
        .filter(|(_, success)| *success)
        .map(|(version, _)| *version)
        .collect();
    tracing::info!(?applied, "migration versions verified");
    Ok(())
}

async fn load_migration_records(
    connection: &mut sqlx::PgConnection,
) -> Result<Vec<(i64, bool)>, StoreError> {
    sqlx::query_as("SELECT version, success FROM _sqlx_migrations ORDER BY version")
        .fetch_all(&mut *connection)
        .await
        .map_err(StoreError::Database)
}

fn migration_state_detail(embedded: &[i64], records: &[(i64, bool)]) -> String {
    let applied: Vec<i64> = records.iter().map(|(version, _)| *version).collect();
    let failed: Vec<i64> = records
        .iter()
        .filter(|(_, success)| !success)
        .map(|(version, _)| *version)
        .collect();
    let mut detail = format!("embedded versions {embedded:?}, applied versions {applied:?}");
    if !failed.is_empty() {
        detail.push_str(&format!(", failed versions {failed:?}"));
    }
    detail
}

fn verify_migration_state(embedded: &[i64], applied: &[(i64, bool)]) -> Result<(), String> {
    let applied_versions: Vec<i64> = applied.iter().map(|(version, _)| *version).collect();
    let unknown: Vec<i64> = applied_versions
        .iter()
        .copied()
        .filter(|version| !embedded.contains(version))
        .collect();
    let missing: Vec<i64> = embedded
        .iter()
        .copied()
        .filter(|version| !applied_versions.contains(version))
        .collect();
    let failed: Vec<i64> = applied
        .iter()
        .filter(|(version, success)| !success && embedded.contains(version))
        .map(|(version, _)| *version)
        .collect();
    if unknown.is_empty() && missing.is_empty() && failed.is_empty() {
        return Ok(());
    }
    let mut problems = Vec::new();
    if !unknown.is_empty() {
        problems.push(format!(
            "database has applied migrations unknown to this binary (binary is outdated): {unknown:?}"
        ));
    }
    if !missing.is_empty() {
        problems.push(format!(
            "embedded migrations are missing from the database: {missing:?}"
        ));
    }
    if !failed.is_empty() {
        problems.push(format!(
            "embedded migrations are recorded as failed: {failed:?}"
        ));
    }
    Err(format!(
        "embedded versions {embedded:?}, applied versions {applied_versions:?}; {}",
        problems.join("; ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn writer_and_reader_targets() {
        let pools = DbPools::connect(
            "postgres://user:secret@127.0.0.1:55432/mf_primary",
            Some("postgres://user:secret@127.0.0.1:55432/mf_replica"),
            Some(4),
        )
        .expect("build pools");

        assert_eq!(
            pools.writer().connect_options().get_database(),
            Some("mf_primary")
        );
        assert_eq!(
            pools.reader().connect_options().get_database(),
            Some("mf_replica")
        );

        let fallback = DbPools::connect(
            "postgres://user:secret@127.0.0.1:55432/mf_primary",
            None,
            None,
        )
        .expect("build fallback pools");

        assert_eq!(
            fallback.writer().connect_options().get_database(),
            Some("mf_primary")
        );
        assert_eq!(
            fallback.reader().connect_options().get_database(),
            Some("mf_primary")
        );
    }

    #[test]
    fn verify_migration_state_reports_applied_unknown_and_missing_versions() {
        let embedded = [1, 2, 3];

        assert!(verify_migration_state(&embedded, &[(1, true), (2, true), (3, true)]).is_ok());

        let unknown =
            verify_migration_state(&embedded, &[(1, true), (2, true), (3, true), (999, true)])
                .expect_err("unknown applied version must fail");
        assert!(unknown.contains("999"));
        assert!(unknown.contains("outdated"));
        assert!(unknown.contains("1, 2, 3, 999"));

        let missing = verify_migration_state(&embedded, &[(1, true), (2, true)])
            .expect_err("missing embedded version must fail");
        assert!(missing.contains("missing from the database: [3]"));

        let failed = verify_migration_state(&embedded, &[(1, true), (2, true), (3, false)])
            .expect_err("failed embedded version must fail");
        assert!(failed.contains("recorded as failed: [3]"));
    }

    #[test]
    fn migration_failure_error_includes_embedded_and_applied_versions() {
        let state = migration_state_detail(&[1, 2, 3], &[(1, true), (2, true), (3, false)]);
        let error = StoreError::MigrationFailed {
            source: sqlx::migrate::MigrateError::Dirty(3),
            state,
        };
        let rendered = error.to_string();
        assert!(
            rendered.contains("migration 3 is partially applied"),
            "{rendered}"
        );
        assert!(
            rendered.contains("embedded versions [1, 2, 3]"),
            "{rendered}"
        );
        assert!(
            rendered.contains("applied versions [1, 2, 3]"),
            "{rendered}"
        );
        assert!(rendered.contains("failed versions [3]"), "{rendered}");
    }
}
