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

#[tokio::test]
async fn unknown_path_returns_json_not_found() {
    let (status, body) = get("/does-not-exist").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"]["code"], "NOT_FOUND");
    assert!(!body["error"]["message"].as_str().unwrap().is_empty());
}
