use anyhow::Context;
use axum::Router;
use std::future::{Future, IntoFuture};
use std::net::SocketAddr;
use std::time::Duration;
use tokio::net::TcpListener;
use tracing::{error, info, warn};

pub async fn serve<F>(
    listener: TcpListener,
    app: Router,
    shutdown: F,
    shutdown_timeout: Duration,
) -> anyhow::Result<()>
where
    F: Future<Output = ()> + Send + 'static,
{
    let (signal_tx, signal_rx) = tokio::sync::oneshot::channel();
    let server = axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        shutdown.await;
        info!("received shutdown signal; draining connections");
        let _ = signal_tx.send(());
    })
    .into_future();
    tokio::pin!(server);

    let received = tokio::select! {
        result = &mut server => {
            result.context("http server failed")?;
            return Ok(());
        }
        received = signal_rx => received,
    };
    if received.is_err() {
        server.as_mut().await.context("http server failed")?;
        return Ok(());
    }

    match tokio::time::timeout(shutdown_timeout, server.as_mut()).await {
        Ok(result) => result.context("http server failed")?,
        Err(_) => warn!(
            timeout_secs = shutdown_timeout.as_secs(),
            "graceful shutdown timed out; exiting"
        ),
    }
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
        _ = ctrl_c => {}
        _ = terminate => {}
    }
}
