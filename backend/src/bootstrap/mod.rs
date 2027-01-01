pub mod cli;
pub mod server;

use crate::modules::auth::password::generate_temporary_password;
use crate::modules::channel_expiry;
use crate::modules::mail::{self, templates};
use anyhow::Context;
use cli::Command;
use mf_config::Config;
use mf_store::DbPools;
use std::time::Duration;
use tokio::net::TcpListener;
use tracing::{error, info};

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
        Command::NotifyExpiry => run_notify_expiry(config, pools).await,
        Command::SendTestPasswordResetEmail(recipient) => {
            run_send_test_password_reset_email(config, pools, &recipient).await
        }
    }
}

pub async fn run_serve(config: Config, pools: DbPools) -> anyhow::Result<()> {
    if config.db_auto_migrate {
        mf_store::run_migrations(pools.writer()).await?;
        info!("migrations applied");
    }
    crate::modules::auth::policy::sync_from_config(pools.writer(), &config)
        .await
        .context("sync password policy")?;
    crate::modules::auth::initialize_super_admin(&pools, &config)
        .await
        .map_err(anyhow::Error::new)
        .context("failed to initialize super administrator")?;
    if config.smtp.is_some() {
        spawn_expiry_scanner(pools.clone(), config.clone());
    } else {
        info!("channel key expiry background scan disabled: SMTP is not configured");
    }
    let shutdown_timeout = Duration::from_secs(config.shutdown_timeout_secs);
    let http_addr = config.http_addr;
    let app_env = config.app_env.clone();
    let app = crate::api::routes::build_app(crate::state::AppState::new(pools, config)?);
    let listener = TcpListener::bind(http_addr)
        .await
        .with_context(|| format!("failed to bind {http_addr}"))?;
    info!(
        addr = %http_addr,
        env = %app_env,
        "mf-admin listening"
    );
    server::serve(listener, app, server::shutdown_signal(), shutdown_timeout).await?;
    info!("mf-admin stopped");
    Ok(())
}

pub async fn run_migrate(pools: DbPools) -> anyhow::Result<()> {
    mf_store::run_migrations(pools.writer()).await?;
    info!("migrations applied");
    Ok(())
}

pub async fn run_notify_expiry(config: Config, pools: DbPools) -> anyhow::Result<()> {
    channel_expiry::scan_and_notify(&pools, &config, chrono::Utc::now())
        .await
        .map_err(anyhow::Error::msg)?;
    Ok(())
}

async fn run_send_test_password_reset_email(
    config: Config,
    pools: DbPools,
    recipient: &str,
) -> anyhow::Result<()> {
    let recipient = recipient.trim();
    if !crate::modules::common::email_shape_is_valid(recipient) {
        anyhow::bail!("invalid recipient email address");
    }
    let display_name = sqlx::query_scalar::<_, String>(
        "SELECT display_name FROM public.users WHERE lower(email) = lower($1) \
         UNION ALL \
         SELECT display_name FROM public.admin_users WHERE lower(email) = lower($1) \
         LIMIT 1",
    )
    .bind(recipient)
    .fetch_optional(pools.writer())
    .await
    .context("lookup recipient display name")?
    .unwrap_or_else(|| "用户".to_owned());
    let temporary_password = generate_temporary_password();
    let template = templates::password_reset(
        &display_name,
        recipient,
        &temporary_password,
        config.portal_public_url.as_deref(),
        true,
    );
    mail::send_email(&config, vec![recipient.to_owned()], template)
        .await
        .map_err(anyhow::Error::msg)?;
    info!(recipient = %recipient, "test password reset template email sent");
    Ok(())
}

fn spawn_expiry_scanner(pools: DbPools, config: Config) {
    let interval_secs = config.channel_key_expiry_scan_interval_secs;
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(interval_secs));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            if let Err(error) =
                channel_expiry::scan_and_notify(&pools, &config, chrono::Utc::now()).await
            {
                error!(
                    error = %mf_obs::redact_credentials(&error),
                    "channel key expiry background scan failed"
                );
            }
        }
    });
    info!(interval_secs, "channel key expiry background scan started");
}

pub fn report_fatal(error: &anyhow::Error) {
    eprintln!(
        "fatal: {}",
        mf_obs::redact_credentials(&format_error_chain(error))
    );
}

fn format_error_chain(error: &anyhow::Error) -> String {
    let mut rendered = String::new();
    for cause in error.chain() {
        let message = cause.to_string();
        if message.is_empty() || rendered.contains(message.as_str()) {
            continue;
        }
        if !rendered.is_empty() {
            rendered.push_str(": ");
        }
        rendered.push_str(&message);
    }
    rendered
}
