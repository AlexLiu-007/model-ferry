pub mod cli;
pub mod server;

use anyhow::Context;
use cli::Command;
use mf_config::Config;
use mf_store::DbPools;
use tracing::info;

pub async fn run() -> anyhow::Result<()> {
    match dotenvy::dotenv() {
        Ok(_) => {}
        Err(err) if err.not_found() => {}
        Err(err) => return Err(err).context("failed to load .env file"),
    }
    let command = cli::parse_command()?;
    let config = Config::from_env()?;
    mf_obs::init_tracing(&config.log_level)?;
    let pools = DbPools::connect(
        config.db_primary_url.expose(),
        config.db_replica_url.as_ref().map(|url| url.expose()),
        config.db_max_conns,
    )?;

    match command {
        Command::Serve => run_serve(config, pools).await,
        Command::Migrate => run_migrate(pools).await,
    }
}

pub async fn run_serve(config: Config, pools: DbPools) -> anyhow::Result<()> {
    if config.db_auto_migrate {
        mf_store::run_migrations(pools.writer()).await?;
        info!("migrations applied");
    }
    server::serve(config, pools).await
}

pub async fn run_migrate(pools: DbPools) -> anyhow::Result<()> {
    mf_store::run_migrations(pools.writer()).await?;
    info!("migrations applied");
    Ok(())
}
