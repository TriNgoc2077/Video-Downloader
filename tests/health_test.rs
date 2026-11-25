//! Integration tests: build the real router and send it requests in memory
//! (no network port is opened).

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use pastego::config::Config;
use pastego::{AppState, build_app};
use tower::ServiceExt; // provides `.oneshot()`

/// Send one GET request to a fresh app, return status + parsed JSON body.
async fn get(path: &str) -> (StatusCode, serde_json::Value) {
    let app = build_app(AppState::new(Config::default()).unwrap());
    let response = app
        .oneshot(Request::get(path).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap())
}

#[tokio::test]
async fn healthz_returns_ok_and_version() {
    let (status, body) = get("/healthz").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");
    assert_eq!(body["version"], env!("CARGO_PKG_VERSION"));
}

/// Unknown *machine* paths keep the JSON error; unknown page paths get the
/// HTML 404 page since M10 (see `tests/pages_test.rs`).
#[tokio::test]
async fn unknown_api_path_returns_json_not_found() {
    let (status, body) = get("/api/does-not-exist").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"]["code"], "NOT_FOUND");
    assert!(!body["error"]["message"].as_str().unwrap().is_empty());
}

/// `/readyz` for an app whose three tools are all `program`.
async fn readyz_with(program: &str, check: bool) -> (StatusCode, serde_json::Value) {
    let config = Config {
        ytdlp_path: program.into(),
        gallerydl_path: program.into(),
        ffmpeg_path: program.into(),
        ..Config::default()
    };
    let state = AppState::new(config).unwrap();
    if check {
        state.readiness.check_now().await;
    }
    let response = build_app(state)
        .oneshot(Request::get("/readyz").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap())
}

#[tokio::test]
async fn readyz_is_ready_when_every_tool_runs() {
    let (status, body) = readyz_with("true", true).await; // `true --version` exits 0
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ready");
    for tool in ["yt-dlp", "gallery-dl", "ffmpeg"] {
        assert_eq!(body["tools"][tool], "ok", "{body}");
    }
}

#[tokio::test]
async fn readyz_is_503_when_a_tool_is_missing() {
    let (status, body) = readyz_with("/nonexistent/yt-dlp", true).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["status"], "not_ready");
    assert_eq!(body["tools"]["yt-dlp"], "failed");
    // The configured path is never shown to the outside.
    assert!(!body.to_string().contains("nonexistent"), "{body}");
}

#[tokio::test]
async fn readyz_is_503_when_a_tool_fails() {
    let (status, body) = readyz_with("false", true).await; // exits 1
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["tools"]["ffmpeg"], "failed");
}

#[tokio::test]
async fn readyz_is_503_before_the_first_check() {
    let (status, body) = readyz_with("true", false).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["tools"]["gallery-dl"], "unknown");
}
