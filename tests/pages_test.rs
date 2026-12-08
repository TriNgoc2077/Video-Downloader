//! HTML pages and `/static` files (M10): headers, CSP, caching, 404s, compression.

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use axum::response::Response;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use http_body_util::BodyExt;
use pastego::config::Config;
use pastego::{AppState, build_app};
use sha2::{Digest, Sha256};
use tower::ServiceExt;

fn app() -> Router {
    build_app(AppState::new(Config::default()).unwrap())
}

async fn get(uri: &str, headers: &[(&str, &str)]) -> Response {
    let mut request = Request::get(uri);
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    app()
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap()
}

async fn text(response: Response) -> String {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    String::from_utf8(bytes.to_vec()).unwrap()
}

fn header_of<'a>(response: &'a Response, name: &header::HeaderName) -> &'a str {
    response
        .headers()
        .get(name)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
}

/// The text between the first `start` and the next `end`.
fn between<'a>(haystack: &'a str, start: &str, end: &str) -> &'a str {
    let from = haystack.find(start).expect("start marker") + start.len();
    let len = haystack[from..].find(end).expect("end marker");
    &haystack[from..from + len]
}

#[tokio::test]
async fn home_page_is_html_with_title_and_description() {
    let response = get("/", &[]).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        header_of(&response, &header::CONTENT_TYPE),
        "text/html; charset=utf-8"
    );
    assert_eq!(header_of(&response, &header::CACHE_CONTROL), "no-cache");
    let html = text(response).await;
    assert!(html.starts_with("<!doctype html>"));
    assert!(html.contains(r#"<html lang="vi">"#));
    assert!(!between(&html, "<title>", "</title>").is_empty());
    assert!(html.contains(r#"<meta name="description" content="Dán link"#));
    assert!(html.contains("Lấy video"));
}

/// The CSP must allow exactly the `<style>` (and inline `<script>`) the browser receives. Hashing
/// the CSS file would prove nothing if the template altered it (escaping,
/// whitespace), so hash what is actually inside `<style>…</style>`.
#[tokio::test]
async fn csp_hash_matches_the_inlined_style() {
    let response = get("/", &[]).await;
    let csp = header_of(&response, &header::CONTENT_SECURITY_POLICY).to_owned();
    let html = text(response).await;

    let style = between(&html, "<style>", "</style>");
    let expected = format!("'sha256-{}'", STANDARD.encode(Sha256::digest(style)));
    assert!(
        csp.contains(&format!("style-src {expected}")),
        "CSP {csp:?} does not allow the inlined style ({expected})"
    );
    // Same for the one inline script (the theme switch, in <head>).
    let script = between(&html, "<script>", "</script>");
    assert!(script.contains("pg-theme"));
    let expected = format!("'sha256-{}'", STANDARD.encode(Sha256::digest(script)));
    assert!(
        csp.contains(&format!("script-src 'self' {expected}")),
        "CSP {csp:?} does not allow the inline theme script ({expected})"
    );
    assert!(csp.contains("https://*.fbcdn.net"));
    assert!(csp.contains("frame-ancestors 'none'"));
}

#[tokio::test]
async fn pages_have_security_headers_and_no_style_attributes() {
    for path in ["/", "/khong-co"] {
        let response = get(path, &[]).await;
        assert_eq!(
            header_of(&response, &header::REFERRER_POLICY),
            "no-referrer"
        );
        assert_eq!(
            header_of(&response, &header::X_CONTENT_TYPE_OPTIONS),
            "nosniff"
        );
        assert!(header_of(&response, &"permissions-policy".parse().unwrap()).contains("camera=()"));
        // The CSP hash covers the <style> element only: a style="" attribute
        // anywhere else in the page would be blocked.
        let html = text(response).await;
        let css = between(&html, "<style>", "</style>");
        let markup = html.replacen(css, "", 1);
        assert!(!markup.contains("style=\""), "{path}");
    }
}

#[tokio::test]
async fn hashed_static_files_are_cached_forever() {
    let html = text(get("/", &[]).await).await;
    let js = between(&html, r#"<script defer src=""#, r#"""#).to_owned();
    assert!(
        js.starts_with("/static/app.") && js.ends_with(".js"),
        "{js}"
    );

    let response = get(&js, &[]).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        header_of(&response, &header::CONTENT_TYPE),
        "text/javascript; charset=utf-8"
    );
    assert_eq!(
        header_of(&response, &header::CACHE_CONTROL),
        "public, max-age=31536000, immutable"
    );
    assert_eq!(
        header_of(&response, &header::X_CONTENT_TYPE_OPTIONS),
        "nosniff"
    );
    assert!(text(response).await.contains("'use strict'"));

    let icon = between(&html, r#"<link rel="icon" href=""#, r#"""#).to_owned();
    let response = get(&icon, &[]).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(header_of(&response, &header::CONTENT_TYPE), "image/svg+xml");
}

#[tokio::test]
async fn stale_or_unknown_static_names_are_404() {
    for path in [
        "/static/app.0000000000.js",
        "/static/app.js",
        "/static/app.css",
        "/static/..%2Fsrc%2Fmain.rs",
    ] {
        let response = get(path, &[]).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
    }
}

#[tokio::test]
async fn unknown_page_is_html_404_but_unknown_api_path_is_json() {
    let response = get("/khong-co", &[]).await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        header_of(&response, &header::CONTENT_TYPE),
        "text/html; charset=utf-8"
    );
    let html = text(response).await;
    assert!(html.contains("Không tìm thấy trang"));
    assert!(html.contains(r#"<meta name="robots" content="noindex">"#));

    for path in ["/api/khong-co", "/zip", "/dl/a/b"] {
        let response = get(path, &[]).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
        let body: serde_json::Value = serde_json::from_str(&text(response).await).unwrap();
        assert_eq!(body["error"]["code"], "NOT_FOUND", "{path}");
    }
}

#[tokio::test]
async fn pages_and_static_files_are_compressed() {
    let response = get("/", &[("Accept-Encoding", "gzip")]).await;
    assert_eq!(header_of(&response, &header::CONTENT_ENCODING), "gzip");

    let html = text(get("/", &[]).await).await;
    let js = between(&html, r#"<script defer src=""#, r#"""#).to_owned();
    let response = get(&js, &[("Accept-Encoding", "br")]).await;
    assert_eq!(header_of(&response, &header::CONTENT_ENCODING), "br");
}

#[tokio::test]
async fn api_errors_are_not_compressed() {
    let response = get("/dl/not-a-token", &[("Accept-Encoding", "gzip, br")]).await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(header_of(&response, &header::CONTENT_ENCODING), "");
}

/// What `app.js` needs from the home page (M11): the text block is valid
/// JSON with every key the script reads, and the templates it clones exist.
#[tokio::test]
async fn home_page_carries_the_script_text_and_templates() {
    let html = text(get("/", &[]).await).await;
    let json = between(
        &html,
        r#"<script type="application/json" id="pg-text">"#,
        "</script>",
    );
    let strings: serde_json::Value = serde_json::from_str(json).expect("pg-text is JSON");

    let script = include_str!("../static/app.js");
    for key in [
        "busy",
        "empty",
        "noLink",
        "offline",
        "timeout",
        "retry",
        "waitSeconds",
        "gotLink",
    ] {
        assert!(strings[key].is_string(), "pg-text lacks {key:?}");
        assert!(
            script.contains(&format!("T.{key}")),
            "app.js no longer reads {key:?}"
        );
    }
    for id in ["tpl-alert", "tpl-skeleton", "tpl-result"] {
        assert!(html.contains(&format!(r#"<template id="{id}">"#)), "{id}");
    }
    // The text box has no `name`: a submit without JavaScript must not put
    // the pasted message into a URL.
    let textarea = between(&html, "<textarea", ">");
    assert!(!textarea.contains("name="), "{textarea}");
}

// ------------------------------------------------------------------ PWA (M14)

#[tokio::test]
async fn manifest_describes_an_installable_app_with_a_share_target() {
    let response = get("/manifest.webmanifest", &[]).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        header_of(&response, &header::CONTENT_TYPE),
        "application/manifest+json"
    );
    assert_eq!(header_of(&response, &header::CACHE_CONTROL), "no-cache");
    let manifest: serde_json::Value = serde_json::from_str(&text(response).await).unwrap();

    assert_eq!(manifest["short_name"], "PasteGo");
    assert_eq!(manifest["lang"], "vi");
    assert_eq!(manifest["display"], "standalone");
    assert_eq!(manifest["share_target"]["action"], "/share");
    assert_eq!(manifest["share_target"]["method"], "GET");
    assert_eq!(manifest["share_target"]["params"]["text"], "text");

    let icons = manifest["icons"].as_array().unwrap();
    assert!(icons.iter().any(|i| i["purpose"] == "maskable"));
    for icon in icons {
        let src = icon["src"].as_str().unwrap();
        let response = get(src, &[]).await;
        assert_eq!(response.status(), StatusCode::OK, "{src}");
        assert_eq!(header_of(&response, &header::CONTENT_TYPE), "image/png");
    }
}

#[tokio::test]
async fn pages_link_the_manifest_and_apple_icon() {
    let html = text(get("/", &[]).await).await;
    // `use-credentials`: in private mode the manifest needs the access cookie.
    assert!(html.contains(
        r#"<link rel="manifest" href="/manifest.webmanifest" crossorigin="use-credentials">"#
    ));
    let apple = between(&html, r#"<link rel="apple-touch-icon" href=""#, r#"""#).to_owned();
    assert_eq!(get(&apple, &[]).await.status(), StatusCode::OK);
}

#[tokio::test]
async fn service_worker_is_fresh_and_never_touches_api_or_downloads() {
    let response = get("/sw.js", &[]).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        header_of(&response, &header::CONTENT_TYPE),
        "text/javascript; charset=utf-8"
    );
    assert_eq!(header_of(&response, &header::CACHE_CONTROL), "no-cache");
    let sw = text(response).await;
    assert!(!sw.contains("__VERSION__") && !sw.contains("__PRECACHE__"));
    assert!(sw.contains(r"const BYPASS = /^\/(api|dl|zip|share)(\/|$)/;"));

    // It precaches the very script the pages use.
    let html = text(get("/", &[]).await).await;
    let js = between(&html, r#"<script defer src=""#, r#"""#).to_owned();
    assert!(sw.contains(&js), "{js} not precached");
}

#[tokio::test]
async fn offline_page_exists_for_the_service_worker() {
    let response = get("/offline", &[]).await;
    assert_eq!(response.status(), StatusCode::OK);
    let html = text(response).await;
    assert!(html.contains("không có mạng"));
    assert!(html.contains(r#"<meta name="robots" content="noindex">"#));
}

#[tokio::test]
async fn share_fills_in_the_link_found_in_the_shared_text() {
    // What Android sends for "Share → PasteGo" from TikTok: the link is
    // inside `text`, with words (and here, an attempt at HTML) around it.
    let query = "title=TikTok&text=xem%20n%C3%A0y%20%3Cscript%3Ealert(1)%3C%2Fscript%3E%20https%3A%2F%2Fvt.tiktok.com%2FZSa1b2%2F%20h%C3%A0i%20qu%C3%A1";
    let response = get(&format!("/share?{query}"), &[]).await;
    assert_eq!(response.status(), StatusCode::OK);
    let html = text(response).await;

    let textarea = between(&html, "<textarea", "</textarea>");
    assert!(
        textarea.ends_with(">https://vt.tiktok.com/ZSa1b2/"),
        "{textarea}"
    );
    assert!(html.contains(r#"data-autostart="1""#));
    assert!(!html.contains("<script>alert"));
    assert!(html.contains(r#"<meta name="robots" content="noindex">"#));
}

#[tokio::test]
async fn share_without_a_link_says_so() {
    for query in [
        "text=ch%E1%BB%89%20l%C3%A0%20ch%E1%BB%AF",
        "",
        "text=%ZZbroken",
    ] {
        let response = get(&format!("/share?{query}"), &[]).await;
        assert_eq!(response.status(), StatusCode::OK, "{query}");
        let html = text(response).await;
        assert!(html.contains("Không tìm thấy link"), "{query}");
        assert!(!html.contains("data-autostart"), "{query}");
    }
}

#[tokio::test]
async fn home_page_is_not_noindex() {
    let html = text(get("/", &[]).await).await;
    assert!(!html.contains("noindex"));
    // And its status box starts empty (no server-side notice).
    assert!(
        html.contains(r#"<div id="status" class="status" role="status" aria-live="polite"></div>"#)
    );
}

// ------------------------------------------------------- install guide (M15)

#[tokio::test]
async fn install_guide_has_both_platforms_and_the_message_tip() {
    let response = get("/huong-dan-cai-dat", &[]).await;
    assert_eq!(response.status(), StatusCode::OK);
    let html = text(response).await;
    for needle in [
        r#"<details class="platform" id="android" open>"#,
        r#"<details class="platform" id="iphone">"#,
        "Thêm vào MH chính",
        "Cài đặt ứng dụng",
        r#"id="paste-message">Dán nguyên tin nhắn"#,
    ] {
        assert!(html.contains(needle), "missing {needle:?}");
    }
    // Its own script, hashed and served.
    let js = between(&html, r#"<script defer src="/static/install."#, r#"""#);
    let response = get(&format!("/static/install.{js}"), &[]).await;
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn every_page_links_to_the_install_guide() {
    for path in ["/", "/khong-co", "/offline"] {
        let html = text(get(path, &[]).await).await;
        assert!(html.contains(r#"href="/huong-dan-cai-dat""#), "{path}");
    }
}
