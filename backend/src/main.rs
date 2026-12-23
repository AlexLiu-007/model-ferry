#[tokio::main]
async fn main() {
    if let Err(err) = mf_admin::bootstrap::run().await {
        eprintln!("fatal: {}", mf_obs::redact_credentials(&format!("{err:#}")));
        std::process::exit(1);
    }
}
