//! The moreader server binary.
//!
//! `moreader`          start the server
//! `moreader openapi`  print the OpenAPI document (used by `just openapi` and CI)
//! `moreader healthcheck`  exit 0 if the local server is healthy (Docker HEALTHCHECK)
//!
//! The web client (`web/build`) is embedded in the binary and served for every non-API path.
//!
//! Configuration comes from environment variables (see `compose.yaml`):
//! - `MOREADER_BIND` (default `0.0.0.0:8080`): address to listen on.
//! - `MOREADER_CONFIG_DIR` (default `/config`): the writable state folder. It is created if
//!   missing and holds the SQLite database `moreader.db`. Only `moreader` (the server) opens it;
//!   `openapi` and `healthcheck` do not touch it.
//! - `RUST_LOG` (default `info`).

use std::path::PathBuf;

use anyhow::Context;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    match std::env::args().nth(1).as_deref() {
        Some("openapi") => {
            print!("{}", api::openapi_json());
            return Ok(());
        }
        Some("healthcheck") => return healthcheck().await,
        _ => {}
    }

    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    let config_dir =
        PathBuf::from(std::env::var("MOREADER_CONFIG_DIR").unwrap_or_else(|_| "/config".into()));
    std::fs::create_dir_all(&config_dir)
        .with_context(|| format!("cannot create the config folder {}", config_dir.display()))?;
    let db_path = config_dir.join("moreader.db");
    let db = db::Db::open(&db_path)
        .await
        .with_context(|| format!("cannot open the database {}", db_path.display()))?;
    tracing::info!(path = %db_path.display(), "database ready");

    let bind = std::env::var("MOREADER_BIND").unwrap_or_else(|_| "0.0.0.0:8080".into());
    let listener = tokio::net::TcpListener::bind(&bind)
        .await
        .with_context(|| format!("cannot listen on {bind}"))?;
    tracing::info!(version = env!("CARGO_PKG_VERSION"), %bind, "moreader started");

    axum::serve(listener, api::router().merge(webui::router()))
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    db.close().await;
    tracing::info!("moreader stopped");
    Ok(())
}

/// `moreader healthcheck`: exit 0 if the server on this machine answers `/healthz` with 200.
/// Used by the Docker HEALTHCHECK, because the distroless image has no curl.
async fn healthcheck() -> anyhow::Result<()> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let bind = std::env::var("MOREADER_BIND").unwrap_or_else(|_| "0.0.0.0:8080".into());
    let port = bind.rsplit(':').next().unwrap_or("8080");
    let mut stream = tokio::net::TcpStream::connect(format!("127.0.0.1:{port}")).await?;
    stream
        .write_all(b"GET /healthz HTTP/1.0\r\nHost: localhost\r\n\r\n")
        .await?;
    let mut response = Vec::new();
    stream.read_to_end(&mut response).await?;
    let status_line = String::from_utf8_lossy(&response);
    anyhow::ensure!(
        status_line.starts_with("HTTP/1.0 200") || status_line.starts_with("HTTP/1.1 200"),
        "unhealthy: {}",
        status_line.lines().next().unwrap_or("no response")
    );
    Ok(())
}

/// Resolves on Ctrl+C or SIGTERM (what `docker stop` sends).
async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c().await.ok();
    };
    let sigterm = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    tokio::select! {
        () = ctrl_c => {},
        () = sigterm => {},
    }
}
