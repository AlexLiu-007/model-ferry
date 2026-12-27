//! `mf-worker` 进程入口：读取 env 配置、连接 PG、运行 worker 主循环并处理优雅停机。

use anyhow::Context;
use mf_admin::worker::{run_worker, WorkerConfig};

#[tokio::main]
async fn main() {
    if let Err(error) = run().await {
        eprintln!("mf-worker fatal: {error:#}");
        std::process::exit(1);
    }
}

async fn run() -> anyhow::Result<()> {
    match dotenvy::dotenv() {
        Ok(_) => {}
        Err(err) if err.not_found() => {}
        Err(err) => return Err(anyhow::Error::new(err).context("failed to load .env file")),
    }
    let log_level = std::env::var("LOG_LEVEL").unwrap_or_else(|_| "info".to_owned());
    mf_obs::init_tracing(&log_level).map_err(|err| anyhow::anyhow!(err.to_string()))?;
    let config = WorkerConfig::from_env().map_err(anyhow::Error::msg)?;
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(10)
        .connect(&config.database_url)
        .await
        .context("connect worker database")?;
    run_worker(pool, config, shutdown_signal()).await?;
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                let _ = signal.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {}
        _ = terminate => {}
    }
    tracing::info!("shutdown signal received; finishing current batch");
}
