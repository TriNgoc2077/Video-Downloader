//! `POST /api/resolve` with a `FakeExtractor` fed from the real (cleaned)
//! Phase 0 fixtures. No network: only normal (non-short) links are used.

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use pastego::config::Config;
use pastego::extractor::fake::FakeExtractor;
use pastego::extractor::{ExtractErrorKind, Limits, gallerydl, ytdlp};
use pastego::model::{MediaInfo, Source};
use pastego::platform::Platform;
use pastego::token::Job;
use pastego::{AppState, build_app};
use serde_json::{Value, json};
use tower::ServiceExt; // `.oneshot()`

const TT_VIDEO: &str = "https://www.tiktok.com/@dung.mat_ket_noi/video/7658861391901740308";
const TT_PHOTO: &str = "https://www.tiktok.com/@i_miss.h/photo/7665534225449241877";

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!("tests/fixtures/{name}")).unwrap()
}

fn tiktok_video() -> MediaInfo {
    ytdlp::parse(
        &fixture("tt_video.ytdlp.json"),
        Platform::TikTok,
        &Limits::default(),
    )
    .unwrap()
}

fn tiktok_slideshow() -> MediaInfo {
    gallerydl::parse(
        &fixture("tt_photo.gdl.json"),
        Platform::TikTok,
        &Limits::default(),
    )
    .unwrap()
}

fn facebook_reel() -> MediaInfo {
    ytdlp::parse(
        &fixture("fb_reel.ytdlp.json"),
        Platform::Facebook,
        &Limits::default(),
    )
    .unwrap()
}

/// A fresh app around `fake`. Keep the returned `fake` handle to count calls.
/// Rate limits are raised: these tests send many requests from one (test) client;
/// the limits themselves are tested in `limits_test.rs`.
fn app(fake: &Arc<FakeExtractor>) -> (Router, AppState) {
    let config = Config {
        rate_limit_resolve_per_min: 10_000,
        rate_limit_resolve_burst: 10_000,
        ..Config::default()
    };
    let state = AppState::with_extractor(config, fake.clone()).unwrap();
    (build_app(state.clone()), state)
}

fn resolve_request(body: impl Into<Body>, content_type: &str) -> Request<Body> {
    Request::post("/api/resolve")
        .header("content-type", content_type)
        .body(body.into())
        .unwrap()
}

async fn send(app: &Router, request: Request<Body>) -> (StatusCode, Value, String) {
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let text = String::from_utf8(bytes.to_vec()).unwrap();
    let json = serde_json::from_str(&text).unwrap_or(Value::Null);
    (status, json, text)
}

async fn resolve(app: &Router, url: &str) -> (StatusCode, Value, String) {
    let body = json!({ "url": url }).to_string();
    send(app, resolve_request(body, "application/json")).await
}

/// `/dl/<token>` → `<token>`
fn token_of(path: &str) -> &str {
    path.rsplit('/').next().unwrap()
}

#[tokio::test]
async fn single_video_response() {
    let fake = Arc::new(FakeExtractor::ok(tiktok_video()));
    let (app, state) = app(&fake);
    let (status, body, _) = resolve(&app, TT_VIDEO).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["url"], TT_VIDEO);
    assert_eq!(body["platform"], "tiktok");
    assert_eq!(body["id"], "7658861391901740308");
    assert_eq!(body["expires_in"], 3600);
    assert!(body.get("zip_url").is_none(), "one item: no ZIP");

    let item = &body["items"][0];
    assert_eq!(item["kind"], "video");
    assert!(
        item["thumbnail_url"]
            .as_str()
            .unwrap()
            .starts_with("https://")
    );
    let formats = item["formats"].as_array().unwrap();
    let labels: Vec<&str> = formats
        .iter()
        .map(|f| f["label"].as_str().unwrap())
        .collect();
    assert_eq!(labels, ["540p", "1080p"]);
    assert_eq!(formats[0]["compat"], "universal");
    assert_eq!(formats[1]["compat"], "limited");
    assert_eq!(formats[0]["resolution"], 576);
    assert_eq!(formats[0]["has_audio"], true);

    // Each download_url opens to exactly the format it was made for.
    let info = tiktok_video();
    for (i, format) in formats.iter().enumerate() {
        let url = format["download_url"].as_str().unwrap();
        assert!(url.starts_with("/dl/"));
        match state.tokens.open(token_of(url)).unwrap() {
            Job::File {
                source, filename, ..
            } => {
                assert_eq!(source, info.items[0].formats[i].source);
                assert_eq!(filename, format!("Sample title - {}.mp4", labels[i]));
            }
            other => panic!("expected a file job, got {other:?}"),
        }
    }
}

#[tokio::test]
async fn slideshow_gets_a_zip_with_numbered_entries() {
    let fake = Arc::new(FakeExtractor::ok(tiktok_slideshow()));
    let (app, state) = app(&fake);
    let (status, body, _) = resolve(&app, TT_PHOTO).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["items"].as_array().unwrap().len(), 30);

    let zip_url = body["zip_url"].as_str().expect("zip_url");
    assert!(zip_url.starts_with("/zip/"));
    match state.tokens.open(token_of(zip_url)).unwrap() {
        Job::Zip { filename, entries } => {
            assert_eq!(filename, "Ảnh mẫu tiếng Việt 🌸 #test.zip");
            let names: Vec<String> = entries.iter().map(|e| e.name.clone()).collect();
            let mut expected: Vec<String> = (1..=29).map(|i| format!("{i:02}.jpg")).collect();
            expected.push("audio.mp3".into());
            assert_eq!(names, expected);
        }
        other => panic!("expected a zip job, got {other:?}"),
    }
}

#[tokio::test]
async fn response_never_reveals_cdn_urls_or_cookies() {
    for info in [tiktok_video(), facebook_reel()] {
        let fake = Arc::new(FakeExtractor::ok(info.clone()));
        let (app, _) = app(&fake);
        let link = match info.platform {
            Platform::TikTok => TT_VIDEO,
            _ => "https://www.facebook.com/reel/873327428427497",
        };
        let (status, _, text) = resolve(&app, link).await;
        assert_eq!(status, StatusCode::OK);

        assert!(!text.contains("fake-tt_chain_token"));
        assert!(!text.contains("Cookie"));
        assert!(!text.contains("Referer"));
        for format in &info.items[0].formats {
            let urls = match &format.source {
                Source::Direct(r) => vec![&r.url],
                Source::Muxed { video, audio } => vec![&video.url, &audio.url],
            };
            for url in urls {
                assert!(!text.contains(url.as_str()), "{url} leaked");
            }
        }
    }
}

#[tokio::test]
async fn second_request_is_served_from_cache() {
    let fake = Arc::new(FakeExtractor::ok(tiktok_video()));
    let (app, _) = app(&fake);
    for _ in 0..3 {
        let (status, _, _) = resolve(&app, TT_VIDEO).await;
        assert_eq!(status, StatusCode::OK);
    }
    assert_eq!(fake.calls(), 1);
}

#[tokio::test]
async fn tracking_variants_of_one_post_share_the_cache() {
    let fake = Arc::new(FakeExtractor::ok(tiktok_video()));
    let (app, _) = app(&fake);
    for link in [
        TT_VIDEO.to_string(),
        format!("{TT_VIDEO}?is_from_webapp=1&sender_device=pc"),
        TT_VIDEO.replace("https://www.", "http://"),
        TT_VIDEO.replace("https://www.", "https://m."),
    ] {
        let (status, _, _) = resolve(&app, &link).await;
        assert_eq!(status, StatusCode::OK, "{link}");
    }
    assert_eq!(fake.calls(), 1);
}

#[tokio::test]
async fn simultaneous_requests_run_the_extractor_once() {
    let fake = Arc::new(FakeExtractor::ok(tiktok_video()).with_delay(Duration::from_millis(200)));
    let (app, _) = app(&fake);
    let requests: Vec<_> = (0..10)
        .map(|_| {
            let app = app.clone();
            tokio::spawn(async move { resolve(&app, TT_VIDEO).await.0 })
        })
        .collect();
    for request in requests {
        assert_eq!(request.await.unwrap(), StatusCode::OK);
    }
    assert_eq!(fake.calls(), 1);
}

#[tokio::test]
async fn waiter_survives_when_the_first_request_is_cancelled() {
    // A phone that disconnects drops its request; others waiting for the same
    // post must still get an answer (and must not hang).
    let fake = Arc::new(FakeExtractor::ok(tiktok_video()).with_delay(Duration::from_millis(300)));
    let (app, _) = app(&fake);

    let first = {
        let app = app.clone();
        tokio::spawn(async move { resolve(&app, TT_VIDEO).await })
    };
    tokio::time::sleep(Duration::from_millis(50)).await;
    let second = {
        let app = app.clone();
        tokio::spawn(async move { resolve(&app, TT_VIDEO).await })
    };
    tokio::time::sleep(Duration::from_millis(50)).await;
    first.abort();

    let (status, _, _) = tokio::time::timeout(Duration::from_secs(3), second)
        .await
        .expect("the waiting request hung")
        .unwrap();
    assert_eq!(status, StatusCode::OK);
    // The waiter does not hang: it runs the extraction again itself.
    assert_eq!(fake.calls(), 2);
}

#[tokio::test]
async fn failures_are_not_cached() {
    let fake = Arc::new(FakeExtractor::failing(ExtractErrorKind::LoginRequired));
    let (app, _) = app(&fake);
    for _ in 0..2 {
        let (status, body, _) = resolve(&app, TT_VIDEO).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body["error"]["code"], "PRIVATE_OR_LOGIN_REQUIRED");
    }
    assert_eq!(fake.calls(), 2);
}

#[tokio::test]
async fn a_whole_message_works_and_reports_the_link_it_took() {
    let fake = Arc::new(FakeExtractor::ok(tiktok_video()));
    let (app, _) = app(&fake);
    let message =
        format!("xem này 👉 https://youtube.com/x rồi cái này {TT_VIDEO}?_r=1&_t=abc hài quá 😂");
    let (status, body, _) = resolve(&app, &message).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    // The supported link, cleaned (tracking parameters gone).
    assert_eq!(body["url"], TT_VIDEO);
    assert_eq!(body["items"][0]["kind"], "video");
    assert_eq!(fake.calls(), 1);
}

#[tokio::test]
async fn long_messages_fit_in_the_body_limit() {
    let fake = Arc::new(FakeExtractor::ok(tiktok_video()));
    let (app, _) = app(&fake);
    // 4000 characters, as many as the page's text box allows (≈ 11 KB here).
    let caption = "chữ ".repeat(1000 - TT_VIDEO.len() / 4);
    let (status, body, _) = resolve(&app, &format!("{TT_VIDEO} {caption}")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn bad_links_are_rejected_before_extraction() {
    let fake = Arc::new(FakeExtractor::ok(tiktok_video()));
    let (app, _) = app(&fake);
    let cases = [
        // Text with spaces is read as a message since M11.
        ("not a link", "NO_LINK_FOUND"),
        (
            "xem này https://youtube.com/watch?v=1 hay lắm",
            "NO_LINK_FOUND",
        ),
        ("https://www.youtube.com/watch?v=x", "UNSUPPORTED_PLATFORM"),
        ("http://169.254.169.254/latest", "UNSUPPORTED_PLATFORM"),
    ];
    for (link, code) in cases {
        let (status, body, _) = resolve(&app, link).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{link}");
        assert_eq!(body["error"]["code"], code, "{link}");
    }
    assert_eq!(fake.calls(), 0);
}

#[tokio::test]
async fn bad_request_bodies_get_the_standard_json_error() {
    let fake = Arc::new(FakeExtractor::ok(tiktok_video()));
    let (app, _) = app(&fake);
    let cases = [
        resolve_request("{not json", "application/json"),
        resolve_request(r#"{"link": "x"}"#, "application/json"), // wrong field
        resolve_request(r#"{"url": 42}"#, "application/json"),
        resolve_request(r#"{"url": "x"}"#, "text/plain"), // wrong content type
        resolve_request("", "application/json"),
    ];
    for request in cases {
        let (status, body, text) = send(&app, request).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{text}");
        assert_eq!(body["error"]["code"], "INVALID_URL", "{text}");
    }
}
