//! `GET /dl/{token}` against a fake CDN (wiremock). The mux tests need
//! `ffmpeg` and `ffprobe` on PATH (they create their own small sample files).

use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use axum::Router;
use axum::body::Body;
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
use serde_json::Value;
use tower::ServiceExt;
use url::Url;
use wiremock::matchers::{header as has_header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// `config` with a streamer that accepts the local fake CDN.
fn state_with(config: Config, tune: impl FnOnce(&mut Streamer)) -> AppState {
    let fake = Arc::new(FakeExtractor::ok(sample_info(Platform::TikTok)));
    let mut state = AppState::with_extractor(config.clone(), fake).unwrap();
    let mut streamer = Streamer::new(&config, CdnPolicy::loopback_for_tests()).unwrap();
    tune(&mut streamer);
    state.streamer = Arc::new(streamer);
    state
}

fn test_state() -> AppState {
    state_with(Config::default(), |_| {})
}

fn remote(server: &MockServer, at: &str, headers: &[(&str, &str)]) -> Remote {
    Remote {
        url: Url::parse(&format!("{}{at}", server.uri())).unwrap(),
        headers: headers
            .iter()
            .map(|(n, v)| (n.to_string(), v.to_string()))
            .collect(),
    }
}

fn file_url(state: &AppState, source: Source, filename: &str) -> String {
    let job = Job::File {
        source,
        filename: filename.to_string(),
        kind: MediaKind::Video,
    };
    format!("/dl/{}", state.tokens.issue(&job))
}

async fn get(app: &Router, uri: &str, headers: &[(&str, &str)]) -> Response {
    let mut request = Request::get(uri);
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    app.clone()
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap()
}

async fn body_bytes(response: Response) -> Result<Vec<u8>, String> {
    response
        .into_body()
        .collect()
        .await
        .map(|b| b.to_bytes().to_vec())
        .map_err(|e| e.to_string())
}

async fn error_code(response: Response) -> String {
    let json: Value = serde_json::from_slice(&body_bytes(response).await.unwrap()).unwrap();
    json["error"]["code"].as_str().unwrap().to_string()
}

fn header_of(response: &Response, name: header::HeaderName) -> Option<&str> {
    response.headers().get(name).and_then(|v| v.to_str().ok())
}

fn payload(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i % 251) as u8).collect()
}

// ---------------------------------------------------------------- direct

#[tokio::test]
async fn direct_download_streams_the_file_with_the_token_headers() {
    let server = MockServer::start().await;
    let data = payload(5000);
    Mock::given(method("GET"))
        .and(path("/video.mp4"))
        .and(has_header("Referer", "https://www.tiktok.com/"))
        .and(has_header("Cookie", "tt_chain_token=abc"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_bytes(data.clone())
                .insert_header("Content-Type", "application/octet-stream")
                .insert_header("Set-Cookie", "cdn_session=secret")
                .insert_header("Access-Control-Allow-Origin", "*")
                .insert_header("ETag", "\"v1\""),
        )
        .expect(1)
        .mount(&server)
        .await;

    let state = test_state();
    let app = build_app(state.clone());
    let source = Source::Direct(remote(
        &server,
        "/video.mp4",
        &[
            ("Referer", "https://www.tiktok.com/"),
            ("Cookie", "tt_chain_token=abc"),
        ],
    ));
    let response = get(&app, &file_url(&state, source, "Ảnh mẫu - 540p.mp4"), &[]).await;

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        header_of(&response, header::CONTENT_TYPE),
        Some("video/mp4")
    );
    assert_eq!(header_of(&response, header::CONTENT_LENGTH), Some("5000"));
    assert_eq!(header_of(&response, header::ACCEPT_RANGES), Some("bytes"));
    assert_eq!(header_of(&response, header::ETAG), Some("\"v1\""));
    assert_eq!(
        header_of(&response, header::CACHE_CONTROL),
        Some("private, no-store")
    );
    assert_eq!(
        header_of(&response, header::CONTENT_DISPOSITION),
        Some(
            "attachment; filename=\"_nh m_u - 540p.mp4\"; filename*=UTF-8''%E1%BA%A2nh%20m%E1%BA%ABu%20-%20540p.mp4"
        )
    );
    assert!(
        response.headers().get(header::SET_COOKIE).is_none(),
        "CDN cookie leaked"
    );
    assert!(
        response
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .is_none()
    );
    assert_eq!(body_bytes(response).await.unwrap(), data);
}

/// Pages are compressed (M10); downloads never: it would break `Range` and
/// `Content-Length`.
#[tokio::test]
async fn downloads_are_never_compressed() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/video.mp4"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(payload(5000)))
        .mount(&server)
        .await;

    let state = test_state();
    let app = build_app(state.clone());
    let source = Source::Direct(remote(&server, "/video.mp4", &[]));
    let uri = file_url(&state, source, "a.mp4");
    let response = get(&app, &uri, &[("Accept-Encoding", "gzip, br")]).await;

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(header_of(&response, header::CONTENT_ENCODING), None);
    assert_eq!(header_of(&response, header::CONTENT_LENGTH), Some("5000"));
    assert_eq!(body_bytes(response).await.unwrap().len(), 5000);
}

#[tokio::test]
async fn range_requests_are_forwarded() {
    let server = MockServer::start().await;
    let data = payload(5000);
    Mock::given(path("/video.mp4"))
        .and(has_header("Range", "bytes=1000-"))
        .respond_with(
            ResponseTemplate::new(206)
                .set_body_bytes(data[1000..].to_vec())
                .insert_header("Content-Range", "bytes 1000-4999/5000"),
        )
        .mount(&server)
        .await;
    let state = test_state();
    let app = build_app(state.clone());
    let url = file_url(
        &state,
        Source::Direct(remote(&server, "/video.mp4", &[])),
        "v.mp4",
    );

    let response = get(&app, &url, &[("Range", "bytes=1000-")]).await;
    assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(
        header_of(&response, header::CONTENT_RANGE),
        Some("bytes 1000-4999/5000")
    );
    assert_eq!(body_bytes(response).await.unwrap(), data[1000..]);
}

#[tokio::test]
async fn upstream_that_ignores_range_gives_the_whole_file() {
    let server = MockServer::start().await;
    Mock::given(path("/v.mp4"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(payload(300)))
        .mount(&server)
        .await;
    let state = test_state();
    let app = build_app(state.clone());
    let url = file_url(
        &state,
        Source::Direct(remote(&server, "/v.mp4", &[])),
        "v.mp4",
    );
    let response = get(&app, &url, &[("Range", "bytes=100-")]).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(body_bytes(response).await.unwrap().len(), 300);
}

#[tokio::test]
async fn bad_range_from_client_is_not_forwarded() {
    let server = MockServer::start().await;
    Mock::given(path("/v.mp4"))
        .and(has_header("Range", "bytes=0-1,5-9"))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&server)
        .await;
    Mock::given(path("/v.mp4"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(payload(10)))
        .mount(&server)
        .await;
    let state = test_state();
    let app = build_app(state.clone());
    let url = file_url(
        &state,
        Source::Direct(remote(&server, "/v.mp4", &[])),
        "v.mp4",
    );
    let response = get(&app, &url, &[("Range", "bytes=0-1,5-9")]).await;
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn cdn_answers_become_our_error_codes() {
    let server = MockServer::start().await;
    for (at, status) in [
        ("/forbidden", 403),
        ("/gone", 404),
        ("/broken", 500),
        ("/past-end", 416),
    ] {
        let mut template = ResponseTemplate::new(status);
        if status == 416 {
            template = template.insert_header("Content-Range", "bytes */5000");
        }
        Mock::given(path(at))
            .respond_with(template)
            .mount(&server)
            .await;
    }
    let state = test_state();
    let app = build_app(state.clone());
    let url = |at| file_url(&state, Source::Direct(remote(&server, at, &[])), "v.mp4");

    let response = get(&app, &url("/forbidden"), &[]).await;
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(error_code(response).await, "UPSTREAM_BLOCKED");

    let response = get(&app, &url("/gone"), &[]).await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);

    let response = get(&app, &url("/broken"), &[]).await;
    assert_eq!(error_code(response).await, "UPSTREAM_BLOCKED");

    let response = get(&app, &url("/past-end"), &[("Range", "bytes=9000-")]).await;
    assert_eq!(response.status(), StatusCode::RANGE_NOT_SATISFIABLE);
    assert_eq!(
        header_of(&response, header::CONTENT_RANGE),
        Some("bytes */5000")
    );
}

#[tokio::test]
async fn size_limits() {
    let server = MockServer::start().await;
    let mb = 1024 * 1024;
    // Content-Length 3 MB with a 1 MB limit.
    Mock::given(path("/big"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(payload(3 * mb)))
        .mount(&server)
        .await;
    // A small piece of a big file: the total in Content-Range counts.
    Mock::given(path("/piece"))
        .respond_with(
            ResponseTemplate::new(206)
                .set_body_bytes(payload(100))
                .insert_header("Content-Range", "bytes 0-99/3145728"),
        )
        .mount(&server)
        .await;
    let state = state_with(
        Config {
            max_filesize_mb: 1,
            ..Config::default()
        },
        |_| {},
    );
    let app = build_app(state.clone());
    let url = |at| file_url(&state, Source::Direct(remote(&server, at, &[])), "v.mp4");

    for at in ["/big", "/piece"] {
        let response = get(&app, &url(at), &[("Range", "bytes=0-99")]).await;
        assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE, "{at}");
        assert_eq!(error_code(response).await, "TOO_LARGE");
    }
}

#[tokio::test]
async fn unknown_size_over_the_limit_breaks_the_stream() {
    // A chunked CDN response (no Content-Length): served by a tiny raw server.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut request = [0u8; 4096];
        let _ = socket.read(&mut request).await;
        socket
            .write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n")
            .await
            .unwrap();
        let chunk = vec![b'x'; 256 * 1024];
        for _ in 0..8 {
            // 8 × 256 KB = 2 MB, limit is 1 MB
            let head = format!("{:x}\r\n", chunk.len());
            if socket.write_all(head.as_bytes()).await.is_err()
                || socket.write_all(&chunk).await.is_err()
                || socket.write_all(b"\r\n").await.is_err()
            {
                return;
            }
        }
        let _ = socket.write_all(b"0\r\n\r\n").await;
    });

    let state = state_with(
        Config {
            max_filesize_mb: 1,
            ..Config::default()
        },
        |_| {},
    );
    let app = build_app(state.clone());
    let source = Source::Direct(Remote {
        url: Url::parse(&format!("http://{addr}/stream")).unwrap(),
        headers: vec![],
    });
    let response = get(&app, &file_url(&state, source, "v.mp4"), &[]).await;
    assert_eq!(response.status(), StatusCode::OK, "headers are sent first");
    assert!(
        body_bytes(response).await.is_err(),
        "the body must end with an error"
    );
}

#[tokio::test]
async fn cdn_outside_the_allowlist_is_never_contacted() {
    let server = MockServer::start().await;
    Mock::given(path("/v.mp4"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&server)
        .await;
    // The real policy: 127.0.0.1 is not a CDN.
    let fake = Arc::new(FakeExtractor::ok(sample_info(Platform::TikTok)));
    let state = AppState::with_extractor(Config::default(), fake).unwrap();
    let app = build_app(state.clone());
    let url = file_url(
        &state,
        Source::Direct(remote(&server, "/v.mp4", &[])),
        "v.mp4",
    );
    let response = get(&app, &url, &[]).await;
    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn token_problems() {
    let state = test_state();
    let app = build_app(state.clone());
    let remote = Remote {
        url: Url::parse("http://127.0.0.1:1/x").unwrap(),
        headers: vec![],
    };

    let zip = Job::Zip {
        filename: "x.zip".into(),
        entries: vec![ZipEntry {
            name: "01.jpg".into(),
            remote: remote.clone(),
        }],
    };
    let response = get(&app, &format!("/dl/{}", state.tokens.issue(&zip)), &[]).await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(error_code(response).await, "INVALID_TOKEN");

    let response = get(&app, "/dl/not-a-real-token", &[]).await;
    assert_eq!(error_code(response).await, "INVALID_TOKEN");

    let job = Job::File {
        source: Source::Direct(remote),
        filename: "x.mp4".into(),
        kind: MediaKind::Video,
    };
    let two_hours_ago = pastego::token::unix_now() - 2 * 3600;
    let old = state.tokens.issue_at(&job, two_hours_ago);
    let response = get(&app, &format!("/dl/{old}"), &[]).await;
    assert_eq!(response.status(), StatusCode::GONE);
    assert_eq!(error_code(response).await, "TOKEN_EXPIRED");
}

// ------------------------------------------------------------------- mux

/// Small mp4 files made by ffmpeg once per test run: (video-only, audio-only)
/// in two sizes. `empty_moov` puts the index first, so they can be read
/// front to back without seeking (wiremock does not do Range).
fn samples() -> &'static [(Vec<u8>, Vec<u8>); 2] {
    static SAMPLES: OnceLock<[(Vec<u8>, Vec<u8>); 2]> = OnceLock::new();
    SAMPLES.get_or_init(|| {
        let make = |input: &str, codec: &[&str]| -> Vec<u8> {
            let mut args = vec![
                "-hide_banner",
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                input,
            ];
            args.extend_from_slice(codec);
            args.extend_from_slice(&[
                "-movflags",
                "frag_keyframe+empty_moov",
                "-f",
                "mp4",
                "pipe:1",
            ]);
            let out = Command::new("ffmpeg")
                .args(&args)
                .output()
                .expect("ffmpeg installed");
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            out.stdout
        };
        let h264 = [
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-pix_fmt",
            "yuv420p",
        ];
        [
            (
                make("testsrc=duration=1:size=160x120:rate=10", &h264),
                make("sine=frequency=440:duration=1", &["-c:a", "aac"]),
            ),
            (
                make("testsrc=duration=20:size=640x480:rate=25", &h264),
                make("sine=frequency=440:duration=20", &["-c:a", "aac"]),
            ),
        ]
    })
}

/// Serve a (video, audio) pair under a unique prefix (so `pgrep -f` can find
/// exactly this test's ffmpeg).
async fn serve_pair(
    server: &MockServer,
    prefix: &str,
    pair: &(Vec<u8>, Vec<u8>),
    video_delay: Duration,
) {
    Mock::given(path(format!("/{prefix}/video.mp4")))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_bytes(pair.0.clone())
                .set_delay(video_delay),
        )
        .mount(server)
        .await;
    Mock::given(path(format!("/{prefix}/audio.m4a")))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(pair.1.clone()))
        .mount(server)
        .await;
}

fn muxed(server: &MockServer, prefix: &str) -> Source {
    Source::Muxed {
        video: remote(
            server,
            &format!("/{prefix}/video.mp4"),
            &[("Referer", "https://www.instagram.com/")],
        ),
        audio: remote(server, &format!("/{prefix}/audio.m4a"), &[]),
    }
}

fn ffmpeg_running(marker: &str) -> bool {
    Command::new("pgrep")
        .args(["-f", marker])
        .stdout(Stdio::null())
        .status()
        .unwrap()
        .success()
}

/// Stream types in an mp4, according to ffprobe: e.g. ["video", "audio"].
fn stream_types(mp4: &[u8]) -> Vec<String> {
    let mut child = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_type",
            "-of",
            "csv=p=0",
            "-i",
            "pipe:0",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("ffprobe installed");
    // ffprobe may stop reading once it has seen the streams (big files):
    // a broken pipe here is fine.
    let _ = child.stdin.take().unwrap().write_all(mp4);
    let out = child.wait_with_output().unwrap();
    String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect()
}

#[tokio::test]
async fn muxed_download_joins_video_and_audio() {
    let server = MockServer::start().await;
    serve_pair(&server, "join", &samples()[0], Duration::ZERO).await;
    let state = test_state();
    let app = build_app(state.clone());

    let response = get(
        &app,
        &file_url(&state, muxed(&server, "join"), "reel - 1080p.mp4"),
        &[],
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        header_of(&response, header::CONTENT_TYPE),
        Some("video/mp4")
    );
    assert_eq!(header_of(&response, header::ACCEPT_RANGES), Some("none"));
    assert!(response.headers().get(header::CONTENT_LENGTH).is_none());
    let mp4 = body_bytes(response).await.unwrap();
    assert_eq!(stream_types(&mp4), ["video", "audio"]);
}

#[tokio::test]
async fn muxed_download_with_a_refused_input_fails_before_the_headers() {
    let server = MockServer::start().await;
    Mock::given(path("/refused/video.mp4"))
        .respond_with(ResponseTemplate::new(403))
        .mount(&server)
        .await;
    Mock::given(path("/refused/audio.m4a"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(samples()[0].1.clone()))
        .mount(&server)
        .await;
    let state = test_state();
    let app = build_app(state.clone());
    let response = get(
        &app,
        &file_url(&state, muxed(&server, "refused"), "x.mp4"),
        &[],
    )
    .await;
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(error_code(response).await, "UPSTREAM_BLOCKED");
}

#[tokio::test]
async fn ffmpeg_is_killed_when_the_client_leaves_before_the_first_byte() {
    let marker = "kill-before-first-byte-5d1e";
    let server = MockServer::start().await;
    serve_pair(&server, marker, &samples()[0], Duration::from_secs(10)).await;
    let state = test_state();
    let app = build_app(state.clone());
    let url = file_url(&state, muxed(&server, marker), "x.mp4");

    let request = tokio::spawn(async move { get(&app, &url, &[]).await });
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(
        ffmpeg_running(marker),
        "ffmpeg should be waiting for the slow CDN"
    );
    request.abort(); // the phone goes away
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(
        !ffmpeg_running(marker),
        "ffmpeg still running after the client left"
    );
}

#[tokio::test]
async fn ffmpeg_is_killed_when_the_client_leaves_midway() {
    let marker = "kill-midway-9a4c";
    let server = MockServer::start().await;
    serve_pair(&server, marker, &samples()[1], Duration::ZERO).await;
    let state = test_state();
    let app = build_app(state.clone());

    let response = get(
        &app,
        &file_url(&state, muxed(&server, marker), "x.mp4"),
        &[],
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let mut body = response.into_body();
    let first = body.frame().await.unwrap().unwrap();
    assert!(first.is_data());
    // We stopped reading: the output (~300 KB) cannot fit in the pipe, so
    // ffmpeg is stuck writing — still alive.
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(
        ffmpeg_running(marker),
        "test setup: ffmpeg should still be running"
    );

    drop(body); // the phone goes away
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(
        !ffmpeg_running(marker),
        "ffmpeg still running after the client left"
    );
}

#[tokio::test]
async fn too_many_hd_downloads_get_busy() {
    let marker = "busy-3f7b";
    let server = MockServer::start().await;
    serve_pair(&server, marker, &samples()[0], Duration::from_secs(5)).await;
    let state = state_with(
        Config {
            ffmpeg_max_concurrency: 1,
            ..Config::default()
        },
        |streamer| streamer.mux_queue_timeout = Duration::from_millis(100),
    );
    let app = build_app(state.clone());
    let url = file_url(&state, muxed(&server, marker), "x.mp4");

    let first = {
        let (app, url) = (app.clone(), url.clone());
        tokio::spawn(async move { get(&app, &url, &[]).await })
    };
    tokio::time::sleep(Duration::from_millis(200)).await; // first one holds the only slot
    let second = get(&app, &url, &[]).await;
    assert_eq!(second.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(error_code(second).await, "BUSY");
    first.abort();
}

/// What the raw fake CDN does after sending part of the file.
#[derive(Clone, Copy)]
enum AfterPart {
    /// Close the connection (the CDN broke).
    Close,
    /// Keep the connection open and send nothing more (the CDN stalled).
    Stall,
}

/// A tiny HTTP server that announces the full `Content-Length` of `file` but
/// sends only the first half, then closes or stalls. Answers every connection
/// the same way (ffmpeg may reconnect).
async fn broken_cdn(file: Vec<u8>, after: AfterPart) -> std::net::SocketAddr {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                return;
            };
            let file = file.clone();
            tokio::spawn(async move {
                let mut request = [0u8; 8192];
                let _ = socket.read(&mut request).await;
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: video/mp4\r\nContent-Length: {}\r\n\r\n",
                    file.len()
                );
                let _ = socket.write_all(head.as_bytes()).await;
                let _ = socket.write_all(&file[..file.len() / 2]).await;
                if let AfterPart::Stall = after {
                    tokio::time::sleep(Duration::from_secs(60)).await;
                }
                // Dropping `socket` closes the connection.
            });
        }
    });
    addr
}

/// A muxed source whose video comes from the broken CDN at `addr`.
fn muxed_with_broken_video(
    addr: std::net::SocketAddr,
    server: &MockServer,
    prefix: &str,
) -> Source {
    Source::Muxed {
        video: Remote {
            url: Url::parse(&format!("http://{addr}/{prefix}/video.mp4")).unwrap(),
            headers: vec![],
        },
        audio: remote(server, &format!("/{prefix}/audio.m4a"), &[]),
    }
}

#[tokio::test]
async fn muxed_download_cut_short_by_the_cdn_ends_with_an_error() {
    let prefix = "cut-short-2b8e";
    let (video, audio) = samples()[1].clone();
    let addr = broken_cdn(video, AfterPart::Close).await;
    let server = MockServer::start().await;
    Mock::given(path(format!("/{prefix}/audio.m4a")))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(audio))
        .mount(&server)
        .await;
    let state = test_state();
    let app = build_app(state.clone());

    let url = file_url(
        &state,
        muxed_with_broken_video(addr, &server, prefix),
        "x.mp4",
    );
    let response = get(&app, &url, &[]).await;
    assert_eq!(response.status(), StatusCode::OK);
    // A half video must not look like a finished download.
    assert!(
        body_bytes(response).await.is_err(),
        "truncated HD file ended cleanly"
    );
}

#[tokio::test]
async fn muxed_download_from_a_stalled_cdn_gives_up() {
    let prefix = "stalled-6c1d";
    let (video, audio) = samples()[1].clone();
    let addr = broken_cdn(video, AfterPart::Stall).await;
    let server = MockServer::start().await;
    Mock::given(path(format!("/{prefix}/audio.m4a")))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(audio))
        .mount(&server)
        .await;
    let state = state_with(Config::default(), |streamer| {
        streamer.mux_io_timeout = Duration::from_secs(1);
    });
    let app = build_app(state.clone());

    let url = file_url(
        &state,
        muxed_with_broken_video(addr, &server, prefix),
        "x.mp4",
    );
    let started = std::time::Instant::now();
    let response = get(&app, &url, &[]).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = tokio::time::timeout(Duration::from_secs(10), body_bytes(response))
        .await
        .expect("a stalled CDN must not hang the download forever");
    assert!(body.is_err(), "stalled HD file ended cleanly");
    assert!(started.elapsed() < Duration::from_secs(10));
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!ffmpeg_running(prefix), "ffmpeg still running");
}

// ------------------------------------------------ errors seen by a person (M12)

/// A download link opened by the browser itself (a tap on <a href>, an old
/// link from history) gets a readable page; our JavaScript keeps the JSON.
#[tokio::test]
async fn failed_downloads_opened_in_the_browser_get_an_html_page() {
    let state = test_state();
    let app = build_app(state.clone());
    let job = Job::File {
        source: Source::Direct(Remote {
            url: Url::parse("http://127.0.0.1:1/x").unwrap(),
            headers: vec![],
        }),
        filename: "x.mp4".into(),
        kind: MediaKind::Video,
    };
    let expired = state
        .tokens
        .issue_at(&job, pastego::token::unix_now() - 2 * 3600);
    let expired = format!("/dl/{expired}");

    let navigate = [("Sec-Fetch-Mode", "navigate"), ("Accept", "text/html")];
    let response = get(&app, &expired, &navigate).await;
    assert_eq!(response.status(), StatusCode::GONE);
    assert_eq!(
        header_of(&response, header::CONTENT_TYPE),
        Some("text/html; charset=utf-8")
    );
    assert!(header_of(&response, header::CONTENT_SECURITY_POLICY).is_some());
    let html = String::from_utf8(body_bytes(response).await.unwrap()).unwrap();
    assert!(html.contains("Link tải đã hết hạn"), "{html}");

    // Old browsers without Sec-Fetch-*: `Accept: text/html` is enough.
    let response = get(&app, "/zip/bad", &[("Accept", "text/html,*/*")]).await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let html = String::from_utf8(body_bytes(response).await.unwrap()).unwrap();
    assert!(html.contains("Link tải không hợp lệ"));

    // fetch() from our page: JSON as before, even if Accept mentions HTML.
    for headers in [
        &[][..],
        &[("Sec-Fetch-Mode", "cors"), ("Accept", "text/html")][..],
        &[("Sec-Fetch-Mode", "same-origin")][..],
    ] {
        let response = get(&app, &expired, headers).await;
        assert_eq!(response.status(), StatusCode::GONE);
        assert_eq!(error_code(response).await, "TOKEN_EXPIRED", "{headers:?}");
    }
}

#[tokio::test]
async fn too_many_downloads_page_keeps_retry_after() {
    let config = Config {
        max_streams_per_ip: 0,
        ..Config::default()
    };
    let state = state_with(config, |_| {});
    let app = build_app(state);
    let response = get(&app, "/dl/anything", &[("Sec-Fetch-Mode", "navigate")]).await;
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(header_of(&response, header::RETRY_AFTER).is_some());
    let html = String::from_utf8(body_bytes(response).await.unwrap()).unwrap();
    assert!(html.contains("Đang tải nhiều file cùng lúc"));
}

// ------------------------------------------------------------ chunked mux (M30)

/// A fake CDN for one file that honours `Range: bytes=a-b` like YouTube's,
/// remembers every `Range` it was asked for, and can refuse the `fail_at`-th
/// request (counting from 0) with a 403.
#[derive(Clone)]
struct RangeCdn {
    file: Arc<Vec<u8>>,
    ranges: Arc<std::sync::Mutex<Vec<String>>>,
    fail_at: Option<usize>,
}

impl RangeCdn {
    fn new(file: Vec<u8>, fail_at: Option<usize>) -> Self {
        Self {
            file: Arc::new(file),
            ranges: Arc::default(),
            fail_at,
        }
    }

    fn ranges(&self) -> Vec<String> {
        self.ranges.lock().unwrap().clone()
    }
}

impl wiremock::Respond for RangeCdn {
    fn respond(&self, request: &wiremock::Request) -> ResponseTemplate {
        let range = request
            .headers
            .get("range")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        let mut ranges = self.ranges.lock().unwrap();
        ranges.push(range.clone());
        if self.fail_at == Some(ranges.len() - 1) {
            return ResponseTemplate::new(403);
        }
        let Some((start, end)) = range
            .strip_prefix("bytes=")
            .and_then(|r| r.split_once('-'))
            .and_then(|(a, b)| Some((a.parse::<usize>().ok()?, b.parse::<usize>().ok()?)))
        else {
            return ResponseTemplate::new(200).set_body_bytes(self.file.to_vec());
        };
        let len = self.file.len();
        if start >= len {
            return ResponseTemplate::new(416)
                .insert_header("Content-Range", format!("bytes */{len}"));
        }
        let end = end.min(len - 1);
        ResponseTemplate::new(206)
            .insert_header("Content-Range", format!("bytes {start}-{end}/{len}"))
            .set_body_bytes(self.file[start..=end].to_vec())
    }
}

/// Serve `cdn` as the video and the sample sound as the audio of `prefix`;
/// the streamer fetches inputs in chunks of `chunk` bytes.
async fn chunked_setup(prefix: &str, cdn: RangeCdn, chunk: u64) -> (MockServer, AppState, String) {
    let server = MockServer::start().await;
    Mock::given(path(format!("/{prefix}/video.mp4")))
        .respond_with(cdn)
        .mount(&server)
        .await;
    Mock::given(path(format!("/{prefix}/audio.m4a")))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(samples()[1].1.clone()))
        .mount(&server)
        .await;
    let state = state_with(Config::default(), |streamer| {
        streamer.chunk_bytes_for_tests = Some(chunk);
    });
    let url = file_url(&state, muxed(&server, prefix), "short - 1080p.mp4");
    (server, state, url)
}

/// YouTube's CDN serves a whole-file request slowly and resets it after a
/// while; 10 MB `Range` requests come at full speed (what yt-dlp does).
#[tokio::test]
async fn chunked_mux_fetches_the_video_in_ranges() {
    let video = samples()[1].0.clone();
    let len = video.len() as u64;
    let chunk = len / 3 + 1; // three requests
    let cdn = RangeCdn::new(video, None);
    let (_server, state, url) = chunked_setup("chunked-ok", cdn.clone(), chunk).await;

    let response = get(&build_app(state), &url, &[]).await;
    assert_eq!(response.status(), StatusCode::OK);
    let mp4 = body_bytes(response).await.unwrap();
    assert_eq!(stream_types(&mp4), ["video", "audio"]);
    assert_eq!(
        cdn.ranges(),
        [
            format!("bytes=0-{}", chunk - 1),
            format!("bytes={}-{}", chunk, 2 * chunk - 1),
            format!("bytes={}-{}", 2 * chunk, 3 * chunk - 1),
        ],
        "file of {len} bytes"
    );
}

/// A refused chunk midway must not end like a finished (shorter) video.
#[tokio::test]
async fn chunked_mux_with_a_refused_chunk_ends_with_an_error() {
    let video = samples()[1].0.clone();
    let chunk = video.len() as u64 / 3 + 1;
    let cdn = RangeCdn::new(video, Some(1)); // the 2nd range gets a 403
    let (_server, state, url) = chunked_setup("chunked-403", cdn, chunk).await;

    let response = get(&build_app(state), &url, &[]).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(
        body_bytes(response).await.is_err(),
        "truncated HD file ended cleanly"
    );
}

/// The first chunk refused: a proper error before any header is sent.
#[tokio::test]
async fn chunked_mux_with_the_first_chunk_refused_is_blocked() {
    let video = samples()[1].0.clone();
    let chunk = video.len() as u64 / 3 + 1;
    let cdn = RangeCdn::new(video, Some(0));
    let (_server, state, url) = chunked_setup("chunked-first-403", cdn, chunk).await;

    let response = get(&build_app(state), &url, &[]).await;
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(error_code(response).await, "UPSTREAM_BLOCKED");
}

/// The worst case: the CDN refuses a chunk that starts exactly on an mp4
/// fragment boundary. ffmpeg then sees a clean end of its input and exits
/// *successfully* with half a video; only the feeder knows it failed.
#[tokio::test]
async fn chunked_mux_cut_on_a_fragment_boundary_ends_with_an_error() {
    let video = samples()[1].0.clone();
    // Offset of the 2nd `moof` box (its 4-byte size comes before the name).
    let boundary = video
        .windows(4)
        .enumerate()
        .filter(|(_, w)| w == b"moof")
        .map(|(i, _)| i - 4)
        .nth(1)
        .expect("sample has several fragments");
    let cdn = RangeCdn::new(video, Some(1)); // the 2nd range gets a 403
    let (_server, state, url) = chunked_setup("chunked-boundary", cdn, boundary as u64).await;

    let response = get(&build_app(state), &url, &[]).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(
        body_bytes(response).await.is_err(),
        "a video cut on a fragment boundary ended cleanly"
    );
}
