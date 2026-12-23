use sqlx::postgres::{PgConnectOptions, PgPool, PgPoolOptions};
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use thiserror::Error;

pub const MIGRATION_LOCK_KEY: i64 = 0x4D46_4D49_4752_0001;

const ACQUIRE_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("invalid database url: {0}")]
    InvalidUrl(#[source] sqlx::Error),
    #[error("database operation failed: {0}")]
    Database(#[source] sqlx::Error),
    #[error("database migration failed: {0}")]
    Migration(#[source] sqlx::migrate::MigrateError),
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

fn build_pool(options: PgConnectOptions, max_conns: Option<u32>) -> PgPool {
    let mut pool_options = PgPoolOptions::new().acquire_timeout(ACQUIRE_TIMEOUT);
    if let Some(max) = max_conns {
        pool_options = pool_options.max_connections(max);
    }
    pool_options.connect_lazy_with(options)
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
    let result = sqlx::migrate!("../../backend/migrations")
        .run(&mut *connection)
        .await;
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
            Err(StoreError::Migration(err))
        }
    }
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
}
