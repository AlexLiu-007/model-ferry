//! `mf-gateway` 入口：配置加载、快照启动拉取、后台刷新/心跳、HTTP 服务与优雅停机。

use gateway::build_app;
use gateway::config::GatewayConfig;
use gateway::state::AppState;
use std::net::SocketAddr;

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut signal) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            signal.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        _ = ctrl_c => {}
        _ = terminate => {}
    }
}

#[tokio::main]
async fn main() {
    let log_level = std::env::var("LOG_LEVEL").unwrap_or_else(|_| "info".to_owned());
    if let Err(err) = mf_obs::init_tracing(&log_level) {
        eprintln!("failed to initialize tracing: {err}");
    }
    let config = match GatewayConfig::from_env() {
        Ok(config) => config,
        Err(err) => {
            eprintln!("invalid gateway configuration: {err}");
            std::process::exit(2);
        }
    };
    let state = match AppState::new(config.clone()).await {
        Ok(state) => state,
        Err(err) => {
            tracing::error!(error = %err, "failed to initialize gateway state");
            std::process::exit(1);
        }
    };
    match state.refresh_once().await {
        Ok(true) => {}
        Ok(false) => tracing::info!("snapshot not modified at startup"),
        Err(err) => tracing::warn!(
            error = %err,
            "initial snapshot load failed; gateway starts fail-closed and will retry"
        ),
    }
    state.spawn_background_tasks();

    let listener = match tokio::net::TcpListener::bind(&config.bind_addr).await {
        Ok(listener) => listener,
        Err(err) => {
            tracing::error!(error = %err, addr = %config.bind_addr, "failed to bind gateway");
            std::process::exit(1);
        }
    };
    tracing::info!(
        addr = %config.bind_addr,
        node_id = %config.node_id,
        strict_mode = config.strict_mode,
        "mf-gateway listening"
    );
    let app = build_app(state);
    if let Err(err) = axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await
    {
        tracing::error!(error = %err, "gateway server exited with error");
    }
}
