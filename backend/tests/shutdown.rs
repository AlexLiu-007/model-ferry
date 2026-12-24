use mf_admin::api::routes::build_app;
use mf_admin::bootstrap::server::serve;
use mf_admin::state::AppState;
use mf_config::Config;
use mf_store::DbPools;
use std::net::SocketAddr;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;

const UNREACHABLE_DATABASE: &str = "postgres://user:secret@127.0.0.1:1/mf_primary";
const SHUTDOWN_TIMEOUT: Duration = Duration::from_millis(200);

fn test_app() -> axum::Router {
    let config = Config::from_lookup(|name| match name {
        "DB_PRIMARY_URL" => Some(UNREACHABLE_DATABASE.to_owned()),
        "JWT_SECRET" => Some("test-only-jwt-secret-0123456789abcdef".to_owned()),
        _ => None,
    })
    .expect("load test config");
    let pools = DbPools::connect(UNREACHABLE_DATABASE, None, Some(2)).expect("build pools");
    build_app(AppState::new(pools, config).expect("build state"))
}

async fn get(addr: SocketAddr, path: &str) -> String {
    let mut stream = TcpStream::connect(addr).await.expect("connect server");
    let request = format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
    stream
        .write_all(request.as_bytes())
        .await
        .expect("write request");
    let mut response = Vec::new();
    stream
        .read_to_end(&mut response)
        .await
        .expect("read response");
    String::from_utf8(response).expect("utf8 response")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shutdown_timeout_starts_only_after_signal() {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind listener");
    let addr = listener.local_addr().expect("listener address");
    let (signal_tx, signal_rx) = oneshot::channel::<()>();
    let server = tokio::spawn(serve(
        listener,
        test_app(),
        async move {
            let _ = signal_rx.await;
        },
        SHUTDOWN_TIMEOUT,
    ));

    tokio::time::sleep(SHUTDOWN_TIMEOUT * 3).await;
    assert!(
        !server.is_finished(),
        "server exited without a shutdown signal"
    );
    let response = get(addr, "/livez").await;
    assert!(response.contains("200 OK"));
    assert!(response.contains("\"status\":\"ok\""));

    let _ = signal_tx.send(());
    let result = tokio::time::timeout(Duration::from_secs(5), server)
        .await
        .expect("server exits after shutdown signal")
        .expect("server task completes");
    result.expect("server exits cleanly");
}
