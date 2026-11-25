//! The privacy page promises: logs hold no client IP, no pasted link, no post
//! id and no download token (M18). Every log line the app writes during real
//! requests is captured at TRACE level and searched.

use std::io::Write;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::Request;
use http_body_util::BodyExt;
use pastego::config::Config;
use pastego::extractor::ExtractErrorKind;
use pastego::extractor::fake::FakeExtractor;
use pastego::{AppState, build_app};
use serde_json::json;
use tower::ServiceExt;
use tracing_subscriber::fmt::MakeWriter;

const CLIENT: &str = "203.0.113.77";
const LINK: &str = "https://www.tiktok.com/@chu.kenh/video/7301234567890123456";
const POST_ID: &str = "7301234567890123456";

/// Everything written to the log, in memory.
#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Write for Captured {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for Captured {
    type Writer = Self;
    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

impl Captured {
    fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }
}

/// A request as the real server sees it: from `CLIENT`, through no proxy.
fn from_client(mut request: Request<Body>) -> Request<Body> {
    let peer: SocketAddr = format!("{CLIENT}:51000").parse().unwrap();
    request.extensions_mut().insert(ConnectInfo(peer));
    request
}

async fn send(app: &Router, request: Request<Body>) -> Vec<u8> {
    let response = app.clone().oneshot(from_client(request)).await.unwrap();
    response
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes()
        .to_vec()
}

fn resolve(text: &str) -> Request<Body> {
    Request::post("/api/resolve")
        .header("content-type", "application/json")
        .body(Body::from(json!({ "url": text }).to_string()))
        .unwrap()
}

/// Run `requests` against an app built with `fake`, return the log.
async fn logs_of(fake: FakeExtractor, config: Config, requests: Vec<Request<Body>>) -> String {
    let captured = Captured::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(captured.clone())
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .finish();
    // Current-thread test runtime: everything below runs on this thread.
    let _guard = tracing::subscriber::set_default(subscriber);
    let app = build_app(AppState::with_extractor(config, Arc::new(fake)).unwrap());
    for request in requests {
        send(&app, request).await;
    }
    captured.text()
}

fn assert_private(log: &str, extra: &[&str]) {
    assert!(
        !log.is_empty(),
        "nothing was logged: the test proves nothing"
    );
    for secret in [CLIENT, LINK, POST_ID, "@chu.kenh", "chu.kenh"]
        .iter()
        .chain(extra)
    {
        assert!(!log.contains(secret), "log contains {secret:?}:\n{log}");
    }
}

#[tokio::test]
async fn failed_analyses_log_neither_ip_nor_link_nor_post_id() {
    // Tool output that quotes everything (as yt-dlp and gallery-dl do).
    let stderr = format!(
        "ERROR: [TikTok] {POST_ID}: Unable to extract webpage video data\n\
         ERROR: Unsupported URL: {LINK}"
    );
    for kind in [
        ExtractErrorKind::Other,
        ExtractErrorKind::Blocked,
        ExtractErrorKind::NotFound,
    ] {
        let log = logs_of(
            FakeExtractor::failing_with(kind, &stderr),
            Config::default(),
            vec![resolve(&format!("xem nè {LINK} hay lắm"))],
        )
        .await;
        assert!(log.contains("client identified"), "{log}");
        assert!(
            log.contains("[TikTok] <id>:"),
            "the tool output was logged, cleaned:\n{log}"
        );
        assert_private(&log, &[]);
    }
}

#[tokio::test]
async fn rate_limited_clients_are_logged_by_tag_only() {
    let config = Config {
        rate_limit_resolve_per_min: 1,
        rate_limit_resolve_burst: 1,
        ..Config::default()
    };
    let requests = (0..3).map(|_| resolve(LINK)).collect();
    let log = logs_of(
        FakeExtractor::failing(ExtractErrorKind::NotFound),
        config,
        requests,
    )
    .await;
    assert!(log.contains("resolve rate limit"), "{log}");
    assert_private(&log, &[]);
}

#[tokio::test]
async fn download_tokens_never_reach_the_log() {
    let token = "v1AAAAsecret-token-text_0123456789abcdefghijklmnopqrstuvwxyz";
    let requests = vec![
        Request::get(format!("/dl/{token}"))
            .body(Body::empty())
            .unwrap(),
        Request::get(format!("/zip/{token}"))
            .header("sec-fetch-mode", "navigate")
            .body(Body::empty())
            .unwrap(),
    ];
    let log = logs_of(
        FakeExtractor::failing(ExtractErrorKind::Other),
        Config::default(),
        requests,
    )
    .await;
    assert_private(&log, &[token, "secret-token"]);
}

#[tokio::test]
async fn log_client_ip_is_the_only_way_to_see_an_address() {
    let config = Config {
        log_client_ip: true,
        ..Config::default()
    };
    let log = logs_of(
        FakeExtractor::failing(ExtractErrorKind::NotFound),
        config,
        vec![resolve(LINK)],
    )
    .await;
    assert!(log.contains(CLIENT), "debug flag shows the address:\n{log}");
}
