//! The takedown list (M18): posts on it answer `451 CONTENT_REMOVED`, the file
//! is read again when it changes, and a broken file keeps the last list.

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use pastego::config::Config;
use pastego::extractor::Limits;
use pastego::extractor::fake::FakeExtractor;
use pastego::extractor::ytdlp;
use pastego::model::MediaInfo;
use pastego::platform::Platform;
use pastego::takedown::Takedowns;
use pastego::{AppState, build_app};
use serde_json::{Value, json};
use tower::ServiceExt;

/// The fixture's post id (what the extractor returns as `info.id`).
const TT_ID: &str = "7658861391901740308";
const TT_VIDEO: &str = "https://www.tiktok.com/@dung.mat_ket_noi/video/7658861391901740308";

fn tiktok_video() -> MediaInfo {
    let json = std::fs::read("tests/fixtures/tt_video.ytdlp.json").unwrap();
    ytdlp::parse(&json, Platform::TikTok, &Limits::default()).unwrap()
}

/// A fresh, empty temporary directory for one test.
fn temp_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("pastego-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn app_with_list(file: Option<&std::path::Path>) -> (Router, AppState) {
    let config = Config {
        takedown_file: file.map(Into::into),
        rate_limit_resolve_per_min: 10_000,
        rate_limit_resolve_burst: 10_000,
        ..Config::default()
    };
    let fake = Arc::new(FakeExtractor::ok(tiktok_video()));
    let state = AppState::with_extractor(config, fake).unwrap();
    (build_app(state.clone()), state)
}

async fn resolve(app: &Router, url: &str) -> (StatusCode, Value) {
    let request = Request::post("/api/resolve")
        .header("content-type", "application/json")
        .body(Body::from(json!({ "url": url }).to_string()))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[tokio::test]
async fn a_listed_post_is_refused_with_451() {
    let dir = temp_dir("takedown-451");
    let file = dir.join("takedown.txt");
    std::fs::write(&file, format!("# request 1\ntiktok:{TT_ID}\n")).unwrap();
    let (app, _) = app_with_list(Some(&file));

    let (status, body) = resolve(&app, TT_VIDEO).await;
    assert_eq!(status, StatusCode::UNAVAILABLE_FOR_LEGAL_REASONS);
    assert_eq!(body["error"]["code"], "CONTENT_REMOVED");
    assert!(body["error"]["message"].as_str().unwrap().contains("gỡ"));

    // Any way of writing a link to the same post: the check is on the id
    // the extractor returns, not on the link (the fake answers the same post).
    let (status, _) = resolve(&app, &format!("xem nè {TT_VIDEO}?is_from_webapp=1 hay lắm")).await;
    assert_eq!(status, StatusCode::UNAVAILABLE_FOR_LEGAL_REASONS);
}

#[tokio::test]
async fn without_a_list_or_with_other_posts_everything_works() {
    let (app, _) = app_with_list(None);
    assert_eq!(resolve(&app, TT_VIDEO).await.0, StatusCode::OK);

    let dir = temp_dir("takedown-other");
    let file = dir.join("takedown.txt");
    // Same id on another platform, and a different TikTok id: not this post.
    std::fs::write(&file, format!("instagram:{TT_ID}\ntiktok:1{TT_ID}\n")).unwrap();
    let (app, _) = app_with_list(Some(&file));
    assert_eq!(resolve(&app, TT_VIDEO).await.0, StatusCode::OK);

    // A missing file: the server still starts, with an empty list.
    let (app, state) = app_with_list(Some(&dir.join("not-there.txt")));
    assert!(state.takedowns.is_empty());
    assert_eq!(resolve(&app, TT_VIDEO).await.0, StatusCode::OK);
}

#[tokio::test]
async fn a_post_added_later_is_blocked_after_a_reload_even_from_the_cache() {
    let dir = temp_dir("takedown-reload");
    let file = dir.join("takedown.txt");
    std::fs::write(&file, "# empty for now\n").unwrap();
    let (app, state) = app_with_list(Some(&file));

    // Resolved once: now in the media cache.
    assert_eq!(resolve(&app, TT_VIDEO).await.0, StatusCode::OK);

    std::fs::write(&file, format!("# empty for now\ntiktok:{TT_ID}\n")).unwrap();
    assert!(state.takedowns.reload_if_changed(), "the change is seen");
    assert!(
        !state.takedowns.reload_if_changed(),
        "nothing new the second time"
    );
    assert_eq!(
        resolve(&app, TT_VIDEO).await.0,
        StatusCode::UNAVAILABLE_FOR_LEGAL_REASONS,
        "a cache hit is checked too"
    );
}

#[test]
fn a_broken_or_deleted_file_keeps_the_last_list() {
    let dir = temp_dir("takedown-keep");
    let file = dir.join("takedown.txt");
    std::fs::write(&file, "tiktok:111\nfacebook:222\n").unwrap();
    let list = Takedowns::from_file(&file);
    assert_eq!(list.len(), 2);

    std::fs::remove_file(&file).unwrap();
    assert!(!list.reload_if_changed());
    assert!(
        list.contains(Platform::TikTok, "111"),
        "kept after deletion"
    );

    // Bad lines are skipped, good ones still count.
    std::fs::write(
        &file,
        "tiktok:111\nnot a line\nyoutube:9\ninstagram:Abc_1-2\n",
    )
    .unwrap();
    assert!(list.reload_if_changed());
    assert_eq!(list.len(), 2);
    assert!(list.contains(Platform::Instagram, "Abc_1-2"));
    assert!(
        !list.contains(Platform::Facebook, "222"),
        "the new file replaces the list"
    );

    // Emptying the file empties the list.
    std::fs::write(&file, "").unwrap();
    assert!(list.reload_if_changed());
    assert!(list.is_empty());
}
