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

/// The CSP must allow exactly the `<style>` the browser receives. Hashing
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
    assert!(csp.contains("script-src 'self'"));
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
