#[tokio::main]
async fn main() {
    if let Err(error) = mf_admin::bootstrap::run().await {
        mf_admin::bootstrap::report_fatal(&error);
        std::process::exit(1);
    }
}
