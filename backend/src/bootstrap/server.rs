use crate::api::routes::build_app;
use crate::state::AppState;
use anyhow::Context;
use mf_config::Config;
use mf_store::DbPools;
use std::time::Duration;
use tracing::{error, info, warn};

const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(25);

pub async fn serve(config: Config, pools: DbPools) -> anyhow::Result<()> {
    let listener = tokio::net::TcpListener::bind(config.http_addr)
        .await
        .with_context(|| format!("failed to bind {}", config.http_addr))?;
    info!(
        addr = %config.http_addr,
        env = %config.app_env,
        "mf-admin listening"
    );
    let app = build_app(AppState::new(pools, config));
    let server = axum::serve(listener, app).with_graceful_shutdown(shutdown_signal());
    match tokio::time::timeout(SHUTDOWN_TIMEOUT, server).await {
        Ok(result) => result.context("http server failed")?,
        Err(_) => warn!("graceful shutdown timed out; exiting"),
    }
    info!("mf-admin stopped");
    Ok(())
}

pub async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(err) = tokio::signal::ctrl_c().await {
            error!(error = %err, "failed to listen for ctrl-c");
            std::future::pending::<()>().await;
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(err) => {
                error!(error = %err, "failed to listen for sigterm");
                std::future::pending::<()>().await;
            }
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => info!("received shutdown signal; draining connections"),
        _ = terminate => info!("received shutdown signal; draining connections"),
    }
}
