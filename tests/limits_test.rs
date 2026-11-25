//! Abuse limits through the whole app: rate limit on `/api/resolve`, at most
//! N downloads at once per client, trusted-proxy handling, body size, timeout.
//! Every request carries an explicit socket address (`ConnectInfo`), as in
//! the real server.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode, header};
use axum::response::Response;
use http_body_util::BodyExt;
use pastego::config::Config;
use pastego::extractor::fake::{FakeExtractor, sample_info};
use pastego::model::{MediaKind, Remote, Source};
use pastego::platform::Platform;
use pastego::stream::{CdnPolicy, Streamer};
use pastego::token::{Job, ZipEntry};
use pastego::{AppState, build_app};
use serde_json::{Value, json};
use tower::ServiceExt;
use url::Url;
use wiremock::matchers::path;
use wiremock::{Mock, MockServer, ResponseTemplate};

const LINK: &str = "https://www.tiktok.com/@u/video/1";

fn app_with(config: Config, fake: FakeExtractor) -> (Router, AppState) {
    let mut state = AppState::with_extractor(config.clone(), Arc::new(fake)).unwrap();
    state.streamer = Arc::new(Streamer::new(&config, CdnPolicy::loopback_for_tests()).unwrap());
    (build_app(state.clone()), state)
}

fn strict() -> Config {
    Config {
        rate_limit_resolve_per_min: 6,
        rate_limit_resolve_burst: 2,
        max_streams_per_ip: 3,
        ..Config::default()
    }
}

/// Send a request as if it came from `peer`, with optional X-Forwarded-For.
async fn send(
    app: &Router,
    mut request: Request<Body>,
    peer: &str,
    forwarded_for: Option<&str>,
) -> Response {
    let peer: SocketAddr = if peer.contains(':') {
        format!("[{peer}]:5000").parse().unwrap()
    } else {
        format!("{peer}:5000").parse().unwrap()
    };
    request.extensions_mut().insert(ConnectInfo(peer));
    if let Some(value) = forwarded_for {
        request
            .headers_mut()
            .insert("x-forwarded-for", value.parse().unwrap());
    }
    app.clone().oneshot(request).await.unwrap()
}

fn resolve_request(link: &str) -> Request<Body> {
    Request::post("/api/resolve")
        .header("content-type", "application/json")
        .body(Body::from(json!({ "url": link }).to_string()))
        .unwrap()
}

async fn resolve(app: &Router, peer: &str, forwarded_for: Option<&str>) -> Response {
    send(app, resolve_request(LINK), peer, forwarded_for).await
}

async fn error_code(response: Response) -> String {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let json: Value = serde_json::from_slice(&bytes).unwrap();
    json["error"]["code"].as_str().unwrap().to_string()
}

fn ok_fake() -> FakeExtractor {
    FakeExtractor::ok(sample_info(Platform::TikTok))
}

// ------------------------------------------------------------ rate limit

#[tokio::test]
async fn resolve_is_rate_limited_per_client() {
    let (app, _) = app_with(strict(), ok_fake());
    for _ in 0..2 {
        assert_eq!(
            resolve(&app, "1.1.1.1", None).await.status(),
            StatusCode::OK
        );
    }
    let limited = resolve(&app, "1.1.1.1", None).await;
    assert_eq!(limited.status(), StatusCode::TOO_MANY_REQUESTS);
    let retry_after: u64 = limited.headers()[header::RETRY_AFTER]
        .to_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!((1..=10).contains(&retry_after), "{retry_after}");
    assert_eq!(error_code(limited).await, "RATE_LIMITED");

    // Someone else is not affected.
    assert_eq!(
        resolve(&app, "2.2.2.2", None).await.status(),
        StatusCode::OK
    );
}

#[tokio::test]
async fn broken_requests_count_too() {
    let (app, _) = app_with(strict(), ok_fake());
    for _ in 0..2 {
        let request = Request::post("/api/resolve")
            .body(Body::from("garbage"))
            .unwrap();
        assert_eq!(
            send(&app, request, "1.1.1.1", None).await.status(),
            StatusCode::BAD_REQUEST
        );
    }
    assert_eq!(
        resolve(&app, "1.1.1.1", None).await.status(),
        StatusCode::TOO_MANY_REQUESTS
    );
}

#[tokio::test]
async fn forged_forwarded_for_from_an_untrusted_peer_is_ignored() {
    let (app, _) = app_with(strict(), ok_fake());
    // A new fake address each time: still the same client (the socket peer).
    for (i, status) in [
        StatusCode::OK,
        StatusCode::OK,
        StatusCode::TOO_MANY_REQUESTS,
    ]
    .into_iter()
    .enumerate()
    {
        let forged = format!("100.64.0.{i}");
        assert_eq!(
            resolve(&app, "1.1.1.1", Some(&forged)).await.status(),
            status
        );
    }
}

#[tokio::test]
async fn trusted_proxy_passes_the_real_client() {
    let (app, _) = app_with(strict(), ok_fake());
    // Through our proxy (127.0.0.1): the client is 9.9.9.9 …
    assert_eq!(
        resolve(&app, "127.0.0.1", Some("9.9.9.9")).await.status(),
        StatusCode::OK
    );
    // … also when 9.9.9.9 itself sent a fake header that the proxy extended.
    assert_eq!(
        resolve(&app, "127.0.0.1", Some("6.6.6.6, 9.9.9.9"))
            .await
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        resolve(&app, "::ffff:127.0.0.1", Some("7.7.7.7, 9.9.9.9"))
            .await
            .status(),
        StatusCode::TOO_MANY_REQUESTS,
        "3rd request of 9.9.9.9 (IPv4-mapped proxy address is trusted too)"
    );
    // Other clients behind the same proxy are separate.
    assert_eq!(
        resolve(&app, "127.0.0.1", Some("8.8.8.8")).await.status(),
        StatusCode::OK
    );
}

#[tokio::test]
async fn ipv6_clients_are_limited_per_64() {
    let (app, _) = app_with(strict(), ok_fake());
    assert_eq!(
        resolve(&app, "2001:db8:1:2::1", None).await.status(),
        StatusCode::OK
    );
    assert_eq!(
        resolve(&app, "2001:db8:1:2::2", None).await.status(),
        StatusCode::OK
    );
    assert_eq!(
        resolve(&app, "2001:db8:1:2:abcd::99", None).await.status(),
        StatusCode::TOO_MANY_REQUESTS,
        "same /64, new address"
    );
    assert_eq!(
        resolve(&app, "2001:db8:1:3::1", None).await.status(),
        StatusCode::OK
    );
}

// ------------------------------------------------------------ downloads

fn file_request(state: &AppState, server: &MockServer, at: &str) -> Request<Body> {
    let job = Job::File {
        source: Source::Direct(Remote {
            url: Url::parse(&format!("{}{at}", server.uri())).unwrap(),
            headers: vec![],
        }),
        filename: "v.mp4".into(),
        kind: MediaKind::Video,
    };
    Request::get(format!("/dl/{}", state.tokens.issue(&job)))
        .body(Body::empty())
        .unwrap()
}

fn zip_request(state: &AppState, server: &MockServer) -> Request<Body> {
    let entry = |name: &str| ZipEntry {
        name: name.into(),
        remote: Remote {
            url: Url::parse(&format!("{}/v.mp4", server.uri())).unwrap(),
            headers: vec![],
        },
    };
    let job = Job::Zip {
        filename: "all.zip".into(),
        entries: vec![entry("01.mp4"), entry("02.mp4")],
    };
    Request::get(format!("/zip/{}", state.tokens.issue(&job)))
        .body(Body::empty())
        .unwrap()
}

async fn fake_cdn() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(path("/v.mp4"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![7u8; 100_000]))
        .mount(&server)
        .await;
    Mock::given(path("/missing.mp4"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;
    server
}

#[tokio::test]
async fn at_most_three_downloads_at_once_per_client() {
    let server = fake_cdn().await;
    let (app, state) = app_with(strict(), ok_fake());
    let client = "3.3.3.3".parse().unwrap();

    // Three downloads started and not finished (bodies not read yet).
    let mut running = Vec::new();
    for _ in 0..3 {
        let response = send(
            &app,
            file_request(&state, &server, "/v.mp4"),
            "3.3.3.3",
            None,
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.headers()[header::CONTENT_LENGTH],
            "100000",
            "size kept"
        );
        running.push(response);
    }
    assert_eq!(state.limits.streams_of(client), 3);

    let fourth = send(
        &app,
        file_request(&state, &server, "/v.mp4"),
        "3.3.3.3",
        None,
    )
    .await;
    assert_eq!(fourth.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(fourth.headers().contains_key(header::RETRY_AFTER));
    assert_eq!(error_code(fourth).await, "TOO_MANY_DOWNLOADS");

    // Another client can still download.
    let other = send(
        &app,
        file_request(&state, &server, "/v.mp4"),
        "4.4.4.4",
        None,
    )
    .await;
    assert_eq!(other.status(), StatusCode::OK);

    // One download finishes → its slot is free again.
    let finished = running.pop().unwrap();
    let bytes = finished.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(bytes.len(), 100_000);
    assert_eq!(state.limits.streams_of(client), 2);
    let again = send(
        &app,
        file_request(&state, &server, "/v.mp4"),
        "3.3.3.3",
        None,
    )
    .await;
    assert_eq!(again.status(), StatusCode::OK);
}

#[tokio::test]
async fn a_zip_counts_as_a_download_and_leaving_frees_the_slot() {
    let server = fake_cdn().await;
    let (app, state) = app_with(strict(), ok_fake());
    let client = "5.5.5.5".parse().unwrap();

    let zip = send(&app, zip_request(&state, &server), "5.5.5.5", None).await;
    assert_eq!(zip.status(), StatusCode::OK);
    let a = send(
        &app,
        file_request(&state, &server, "/v.mp4"),
        "5.5.5.5",
        None,
    )
    .await;
    let b = send(
        &app,
        file_request(&state, &server, "/v.mp4"),
        "5.5.5.5",
        None,
    )
    .await;
    assert_eq!(state.limits.streams_of(client), 3);
    let fourth = send(
        &app,
        file_request(&state, &server, "/v.mp4"),
        "5.5.5.5",
        None,
    )
    .await;
    assert_eq!(fourth.status(), StatusCode::TOO_MANY_REQUESTS);

    drop(zip); // the phone gives up on the ZIP without reading it
    assert_eq!(state.limits.streams_of(client), 2);
    drop((a, b));
    assert_eq!(state.limits.streams_of(client), 0);
}

#[tokio::test]
async fn failed_downloads_do_not_hold_a_slot() {
    let server = fake_cdn().await;
    let (app, state) = app_with(strict(), ok_fake());
    for _ in 0..5 {
        let response = send(
            &app,
            file_request(&state, &server, "/missing.mp4"),
            "6.6.6.6",
            None,
        )
        .await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
    assert_eq!(state.limits.streams_of("6.6.6.6".parse().unwrap()), 0);
}

// ------------------------------------------------------ body and timeout

#[tokio::test]
async fn oversized_resolve_body_is_refused() {
    let (app, _) = app_with(Config::default(), ok_fake());
    let huge = json!({ "url": "a".repeat(pastego::MAX_RESOLVE_BODY) }).to_string();
    let request = Request::post("/api/resolve")
        .header("content-type", "application/json")
        .body(Body::from(huge))
        .unwrap();
    let response = send(&app, request, "1.1.1.1", None).await;
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(error_code(response).await, "TOO_LARGE");
}

#[tokio::test]
async fn slow_resolve_times_out() {
    let config = Config {
        resolve_timeout: Duration::from_secs(1),
        ..Config::default()
    };
    let (app, _) = app_with(config, ok_fake().with_delay(Duration::from_secs(5)));
    let started = Instant::now();
    let response = resolve(&app, "1.1.1.1", None).await;
    assert_eq!(response.status(), StatusCode::GATEWAY_TIMEOUT);
    assert_eq!(error_code(response).await, "TIMEOUT");
    assert!(started.elapsed() < Duration::from_secs(3));
}

#[tokio::test]
async fn health_check_is_not_limited() {
    let (app, _) = app_with(strict(), ok_fake());
    for _ in 0..20 {
        let request = Request::get("/healthz").body(Body::empty()).unwrap();
        assert_eq!(
            send(&app, request, "1.1.1.1", None).await.status(),
            StatusCode::OK
        );
    }
}
