//! Private mode (`src/access.rs`): without the cookie, every path is a bare
//! 404; `/unlock?key=…` hands the cookie out; health checks stay open.

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use axum::response::Response;
use http_body_util::BodyExt;
use pastego::access::COOKIE_NAME;
use pastego::config::Config;
use pastego::{AppState, build_app};
use tower::ServiceExt;

const KEY: &str = "0123456789abcdef0123456789abcdef";

async fn send(key: Option<&str>, path: &str, cookie: Option<&str>) -> Response {
    let config = Config {
        access_key: key.map(str::to_owned),
        ..Config::default()
    };
    let mut request = Request::get(path);
    if let Some(cookie) = cookie {
        request = request.header(header::COOKIE, cookie);
    }
    build_app(AppState::new(config).unwrap())
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap()
}

async fn body(response: Response) -> String {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    String::from_utf8(bytes.to_vec()).unwrap()
}

/// The `name=value` part of the `Set-Cookie` that `/unlock` answers with.
async fn unlock_cookie() -> String {
    let response = send(Some(KEY), &format!("/unlock?key={KEY}"), None).await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let set_cookie = response.headers()[header::SET_COOKIE].to_str().unwrap();
    set_cookie.split(';').next().unwrap().to_owned()
}

#[tokio::test]
async fn without_a_key_the_site_is_open() {
    let response = send(None, "/", None).await;
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn without_the_cookie_every_path_is_the_same_bare_404() {
    for path in [
        "/",
        "/api/resolve",
        "/dl/abc",
        "/manifest.webmanifest",
        "/robots.txt",
        "/does-not-exist",
    ] {
        let response = send(Some(KEY), path, None).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
        assert_eq!(body(response).await, "Not Found", "{path}");
    }
}

#[tokio::test]
async fn health_checks_stay_open() {
    let response = send(Some(KEY), "/healthz", None).await;
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn wrong_or_missing_key_does_not_unlock() {
    for path in [
        "/unlock",
        "/unlock?key=",
        "/unlock?key=0123456789abcdef0123456789abcdeX",
        "/unlock?key=0123456789abcdef",
    ] {
        let response = send(Some(KEY), path, None).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
        assert!(response.headers().get(header::SET_COOKIE).is_none());
    }
}

#[tokio::test]
async fn right_key_sets_a_safe_cookie_and_goes_home() {
    let response = send(Some(KEY), &format!("/unlock?key={KEY}"), None).await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(response.headers()[header::LOCATION], "/");
    assert_eq!(response.headers()[header::REFERRER_POLICY], "no-referrer");
    let set_cookie = response.headers()[header::SET_COOKIE].to_str().unwrap();
    assert!(set_cookie.starts_with(&format!("{COOKIE_NAME}=")));
    for part in [
        "HttpOnly",
        "Secure",
        "SameSite=Lax",
        "Path=/",
        "Max-Age=31536000",
    ] {
        assert!(set_cookie.contains(part), "{set_cookie}");
    }
    // The cookie holds a hash, never the key itself.
    assert!(!set_cookie.contains(KEY));
}

#[tokio::test]
async fn the_cookie_opens_every_page() {
    let cookie = unlock_cookie().await;
    for path in ["/", "/manifest.webmanifest", "/share?text=hi"] {
        let response = send(Some(KEY), path, Some(&format!("theme=x; {cookie}"))).await;
        assert_ne!(response.status(), StatusCode::NOT_FOUND, "{path}");
    }
}

#[tokio::test]
async fn a_cookie_from_another_key_is_refused() {
    let cookie = unlock_cookie().await;
    let other = "ffffffffffffffffffffffffffffffff";
    let response = send(Some(other), "/", Some(&cookie)).await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    let response = send(Some(KEY), "/", Some(&format!("{COOKIE_NAME}=forged"))).await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[test]
fn access_key_must_be_long_and_url_safe() {
    let read = |value: &str| {
        let value = value.to_owned();
        Config::from_lookup(move |k| (k == "ACCESS_KEY").then(|| value.clone()))
    };
    assert_eq!(read("").unwrap().access_key, None);
    assert_eq!(read(KEY).unwrap().access_key.as_deref(), Some(KEY));
    let short = read("short").unwrap_err().to_string();
    assert!(short.contains("at least 32") && !short.contains("short\""));
    assert!(read("0123456789abcdef0123456789abcde+/=").is_err());
}
