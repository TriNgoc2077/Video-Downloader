//! `HttpRedirects` against a fake HTTP server (wiremock) — real network code,
//! no Internet needed. The live test at the bottom does use the Internet and
//! only runs with `cargo test -- --ignored`.

use std::time::Duration;

use pastego::error::{AppError, ErrorCode};
use pastego::platform::{self, HttpRedirects, REDIRECT_TIMEOUT, Redirects, UrlKind};
use url::Url;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn client() -> HttpRedirects {
    HttpRedirects::new(Duration::from_secs(2)).unwrap()
}

/// Make `GET <path>` on `server` answer `status` with an optional `Location`,
/// and require it to be called exactly `times` times (checked when `server` is dropped).
async fn mock(server: &MockServer, at: &str, status: u16, location: Option<&str>, times: u64) {
    let mut response = ResponseTemplate::new(status);
    if let Some(location) = location {
        response = response.insert_header("Location", location);
    }
    Mock::given(method("GET"))
        .and(path(at))
        .respond_with(response)
        .expect(times)
        .mount(server)
        .await;
}

fn url(server: &MockServer, path: &str) -> Url {
    Url::parse(&format!("{}{path}", server.uri())).unwrap()
}

#[tokio::test]
async fn returns_location_without_following_it() {
    let server = MockServer::start().await;
    let target = format!("{}/target", server.uri());
    mock(&server, "/short", 301, Some(&target), 1).await;
    mock(&server, "/target", 200, None, 0).await; // must NOT be requested

    let next = client()
        .next_location(&url(&server, "/short"))
        .await
        .unwrap();
    assert_eq!(next.unwrap().as_str(), target);
}

/// Facebook answers `400` to a browser `User-Agent` that comes without the
/// `Sec-Fetch-*` headers every real browser sends (seen 2026-11-30 on
/// `facebook.com/share/…` and `fb.watch`). The mock only redirects when the
/// headers of a top-level navigation are present.
#[tokio::test]
async fn sends_the_headers_of_a_browser_navigation() {
    let server = MockServer::start().await;
    let target = format!("{}/target", server.uri());
    Mock::given(method("GET"))
        .and(path("/share/r/1A"))
        .and(header("Sec-Fetch-Mode", "navigate"))
        .and(header("Sec-Fetch-Dest", "document"))
        .and(header("Sec-Fetch-Site", "none"))
        .respond_with(ResponseTemplate::new(302).insert_header("Location", target.as_str()))
        .expect(1)
        .mount(&server)
        .await;
    // Anything else gets what Facebook gives it.
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(400))
        .mount(&server)
        .await;

    let next = client()
        .next_location(&url(&server, "/share/r/1A"))
        .await
        .unwrap();
    assert_eq!(next.unwrap().as_str(), target);
}

#[tokio::test]
async fn relative_location_is_resolved() {
    let server = MockServer::start().await;
    mock(&server, "/short", 302, Some("/@u/video/1?x=1"), 1).await;

    let next = client()
        .next_location(&url(&server, "/short"))
        .await
        .unwrap();
    assert_eq!(next.unwrap(), url(&server, "/@u/video/1?x=1"));
}

#[tokio::test]
async fn non_redirect_answers() {
    let server = MockServer::start().await;
    mock(&server, "/ok", 200, None, 1).await;
    mock(&server, "/missing", 404, None, 1).await;
    mock(&server, "/bad-code", 400, None, 1).await;
    mock(&server, "/slow-down", 429, None, 1).await;
    mock(&server, "/broken", 500, None, 1).await;
    mock(&server, "/no-location", 301, None, 1).await;

    let c = client();
    let code = |r: Result<Option<Url>, AppError>| r.unwrap_err().code;
    assert_eq!(c.next_location(&url(&server, "/ok")).await.unwrap(), None);
    assert_eq!(
        code(c.next_location(&url(&server, "/missing")).await),
        ErrorCode::NotFound
    );
    assert_eq!(
        code(c.next_location(&url(&server, "/bad-code")).await),
        ErrorCode::NotFound
    );
    assert_eq!(
        code(c.next_location(&url(&server, "/slow-down")).await),
        ErrorCode::UpstreamBlocked
    );
    assert_eq!(
        code(c.next_location(&url(&server, "/broken")).await),
        ErrorCode::UpstreamBlocked
    );
    assert_eq!(
        code(c.next_location(&url(&server, "/no-location")).await),
        ErrorCode::UpstreamBlocked
    );
}

#[tokio::test]
async fn slow_server_times_out() {
    let server = MockServer::start().await;
    Mock::given(path("/slow"))
        .respond_with(ResponseTemplate::new(301).set_delay(Duration::from_secs(5)))
        .mount(&server)
        .await;

    let quick = HttpRedirects::new(Duration::from_millis(200)).unwrap();
    let err = quick
        .next_location(&url(&server, "/slow"))
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::Timeout);
}

/// Sends every request to the wiremock server instead of the real host:
/// `https://vt.tiktok.com/ZS1/` -> `<mock>/vt.tiktok.com/ZS1/`.
/// Lets `platform::resolve` run end to end over real HTTP, with its whitelist
/// checks untouched.
struct ViaMock {
    inner: HttpRedirects,
    base: String,
}

impl Redirects for ViaMock {
    async fn next_location(&self, url: &Url) -> Result<Option<Url>, AppError> {
        let host = url.host_str().unwrap();
        let mocked = Url::parse(&format!("{}/{host}{}", self.base, url.path())).unwrap();
        self.inner.next_location(&mocked).await
    }
}

#[tokio::test]
async fn resolve_end_to_end_over_http() {
    let server = MockServer::start().await;
    mock(
        &server,
        "/vt.tiktok.com/ZS1/",
        301,
        Some("https://www.tiktok.com/@u/photo/42?_r=1&_t=abc"),
        1,
    )
    .await;
    let via = ViaMock {
        inner: client(),
        base: server.uri(),
    };

    let link = platform::resolve("https://vt.tiktok.com/ZS1/", &via)
        .await
        .unwrap();
    assert_eq!(link.as_str(), "https://www.tiktok.com/@u/photo/42");
    assert_eq!(link.kind(), UrlKind::Photo);
}

#[tokio::test]
async fn redirect_to_internal_address_is_never_requested() {
    let server = MockServer::start().await;
    // The short link points at the mock server's own address (127.0.0.1:PORT).
    let secret = format!("{}/secret", server.uri());
    mock(&server, "/vt.tiktok.com/evil/", 301, Some(&secret), 1).await;
    mock(&server, "/secret", 200, None, 0).await; // must NOT be requested

    let via = ViaMock {
        inner: client(),
        base: server.uri(),
    };
    let err = platform::resolve("https://vt.tiktok.com/evil/", &via)
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::UnsupportedPlatform);
}

/// Real TikTok. Run with `cargo test -- --ignored`. The sample may expire;
/// replace it with any `vt.tiktok.com` photo link if it does.
#[tokio::test]
#[ignore = "needs Internet"]
async fn live_tiktok_short_link() {
    let http = HttpRedirects::new(REDIRECT_TIMEOUT).unwrap();
    let link = platform::resolve("https://vt.tiktok.com/ZSs8yMCkY/", &http)
        .await
        .unwrap();
    assert_eq!(link.url().host_str(), Some("www.tiktok.com"));
    assert_eq!(link.kind(), UrlKind::Photo);
    assert!(link.url().query().is_none(), "tracking params left: {link}");
}

/// Real Facebook share links (`/share/r/`, `/share/v/`). Run with
/// `cargo test -- --ignored`. The samples may be deleted; replace them with any
/// public reel's "Copy link" if they are.
#[tokio::test]
#[ignore = "needs Internet"]
async fn live_facebook_share_links() {
    let http = HttpRedirects::new(REDIRECT_TIMEOUT).unwrap();
    for share in [
        "https://www.facebook.com/share/r/1A66yVdjTo/",
        "https://www.facebook.com/share/v/1E7ReC8XVc/",
    ] {
        let link = platform::resolve(share, &http)
            .await
            .unwrap_or_else(|e| panic!("{share}: {e:?}"));
        assert_eq!(link.url().host_str(), Some("www.facebook.com"), "{share}");
        assert_eq!(link.kind(), UrlKind::Video, "{share} -> {link}");
        assert!(link.url().query().is_none(), "tracking params left: {link}");
    }
}
