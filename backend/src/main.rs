use anyhow::{bail, Context};
use mf_admin::{build_app, AppState};
use mf_config::Config;
use mf_store::DbPools;
use std::time::Duration;
use tracing::{error, info, warn};

const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(25);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Command {
    Serve,
    Migrate,
}

#[tokio::main]
async fn main() {
    if let Err(err) = run().await {
        eprintln!("fatal: {}", mf_obs::redact_credentials(&format!("{err:#}")));
        std::process::exit(1);
    }
}

async fn run() -> anyhow::Result<()> {
    match dotenvy::dotenv() {
        Ok(_) => {}
        Err(err) if err.not_found() => {}
        Err(err) => return Err(err).context("failed to load .env file"),
    }
    let command = parse_command()?;
    let config = Config::from_env()?;
    mf_obs::init_tracing(&config.log_level)?;
    let pools = DbPools::connect(
        config.db_primary_url.expose(),
        config.db_replica_url.as_ref().map(|url| url.expose()),
        config.db_max_conns,
    )?;

    match command {
        Command::Migrate => {
            mf_store::run_migrations(pools.writer()).await?;
            info!("migrations applied");
            Ok(())
        }
        Command::Serve => {
            if config.db_auto_migrate {
                mf_store::run_migrations(pools.writer()).await?;
                info!("migrations applied");
            }
            serve(config, pools).await
        }
    }
}

fn parse_command() -> anyhow::Result<Command> {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        None => Ok(Command::Serve),
        Some("migrate") => {
            if args.next().is_some() {
                bail!("unexpected arguments after migrate");
            }
            Ok(Command::Migrate)
        }
        Some(other) => bail!("unknown command: {other}"),
    }
}

async fn serve(config: Config, pools: DbPools) -> anyhow::Result<()> {
    let listener = tokio::net::TcpListener::bind(config.http_addr)
        .await
        .with_context(|| format!("failed to bind {}", config.http_addr))?;
    info!(
        addr = %config.http_addr,
        env = %config.app_env,
        "mf-admin listening"
    );
    let app = build_app(AppState::new(pools));
    let server = axum::serve(listener, app).with_graceful_shutdown(shutdown_signal());
    match tokio::time::timeout(SHUTDOWN_TIMEOUT, server).await {
        Ok(result) => result.context("http server failed")?,
        Err(_) => warn!("graceful shutdown timed out; exiting"),
    }
    info!("mf-admin stopped");
    Ok(())
}

async fn shutdown_signal() {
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
