//! Process entry point: load config, set up logging, run the server, shut down cleanly.

use std::net::SocketAddr;
use std::time::Duration;

use pastego::config::Config;
use pastego::readiness::CHECK_INTERVAL;
use pastego::{AppState, build_app};
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tracing_subscriber::EnvFilter;

/// How long in-flight downloads get to finish after a shutdown signal.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(10);

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // A local `.env` file is optional (only used in development).
    dotenvy::dotenv().ok();
    init_logging();

    let config = Config::from_env()?;
    // A release build still pointing at localhost = forgot to set it on the
    // server: canonical links and the sitemap would all be wrong.
    if !cfg!(debug_assertions) && config.base_url_is_local() {
        tracing::warn!(
            public_base_url = %config.public_base_url,
            "PUBLIC_BASE_URL points at this machine; set it to the real address (https://pastego.site)"
        );
    }
    if config.log_client_ip {
        tracing::warn!("LOG_CLIENT_IP is on: logs contain real client IPs (debugging only)");
    }
    if config.access_key.is_some() {
        tracing::info!("private mode: open /unlock?key=<ACCESS_KEY> once per device");
    } else if !cfg!(debug_assertions) {
        tracing::warn!("ACCESS_KEY is not set: the site answers everyone");
    }
    if let Some(file) = &config.youtube_cookies_file {
        // The path only, never the content (a spare account's session).
        if file.is_file() {
            tracing::info!(file = %file.display(), "YouTube cookies on");
        } else {
            tracing::warn!(file = %file.display(), "YOUTUBE_COOKIES_FILE does not exist: YouTube links will fail");
        }
    }
    if let Some(client) = &config.youtube_player_client {
        tracing::info!(client = %client, "YouTube player client set");
    }
    let addr = config.bind_addr;
    let state = AppState::new(config)?;
    // Checks yt-dlp / gallery-dl / ffmpeg now and every minute (for `/readyz`).
    state.readiness.spawn_checks(CHECK_INTERVAL);
    // Re-reads TAKEDOWN_FILE when it changes (no restart needed).
    state.takedowns.spawn_reload();
    let app = build_app(state);

    let listener = TcpListener::bind(addr).await?;
    tracing::info!(%addr, "PasteGo listening");

    // The server stops accepting new connections when `stop_rx` receives a value.
    let (stop_tx, stop_rx) = oneshot::channel::<()>();
    let server = axum::serve(
        listener,
        // Gives handlers access to the client's socket address (needed for rate limits later).
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async {
        stop_rx.await.ok();
    });
    let mut server_task = tokio::spawn(server.into_future());

    // Wait for whichever comes first: the server crashing, or Ctrl+C / SIGTERM.
    tokio::select! {
        result = &mut server_task => {
            result??;
            return Ok(());
        }
        _ = shutdown_signal() => {
            tracing::info!("shutdown signal received, finishing in-flight requests");
        }
    }

    stop_tx.send(()).ok();
    match tokio::time::timeout(SHUTDOWN_GRACE, server_task).await {
        Ok(result) => result??,
        Err(_) => tracing::warn!("grace period over, forcing shutdown"),
    }
    tracing::info!("bye");
    Ok(())
}

/// `LOG_FORMAT=json` for production, pretty text otherwise.
/// Verbosity comes from `RUST_LOG` (default: `info`).
fn init_logging() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let builder = tracing_subscriber::fmt().with_env_filter(filter);
    if std::env::var("LOG_FORMAT").as_deref() == Ok("json") {
        builder.json().init();
    } else {
        builder.init();
    }
}

/// Resolves when the process is asked to stop (Ctrl+C, or SIGTERM from Docker).
async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c().await.ok();
    };

    #[cfg(unix)]
    let terminate = async {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut sig) = signal(SignalKind::terminate()) {
            sig.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
}
