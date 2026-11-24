//! `GET /zip/{token}` against a fake CDN (wiremock). The archive is checked by
//! independent readers: the `zip` crate, `unzip -t`, Python's zipfile, and —
//! when installed — Java's ZipInputStream, which reads front to back.

use std::io::{Cursor, Read};
use std::process::Command;
use std::sync::Arc;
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
use wiremock::matchers::path;
use wiremock::{Mock, MockServer, ResponseTemplate};

fn state_with(config: Config) -> AppState {
    let fake = Arc::new(FakeExtractor::ok(sample_info(Platform::TikTok)));
    let mut state = AppState::with_extractor(config.clone(), fake).unwrap();
    state.streamer = Arc::new(Streamer::new(&config, CdnPolicy::loopback_for_tests()).unwrap());
    state
}

fn entry(server: &MockServer, name: &str) -> ZipEntry {
    ZipEntry {
        name: name.to_string(),
        remote: Remote {
            url: Url::parse(&format!("{}/{name}", server.uri())).unwrap(),
            headers: vec![("Referer".into(), "https://www.tiktok.com/".into())],
        },
    }
}

fn zip_url(state: &AppState, entries: Vec<ZipEntry>) -> String {
    let job = Job::Zip {
        filename: "Ảnh mẫu 🌸.zip".into(),
        entries,
    };
    format!("/zip/{}", state.tokens.issue(&job))
}

async fn serve(server: &MockServer, name: &str, data: Vec<u8>) {
    Mock::given(path(format!("/{name}")))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(data))
        .mount(server)
        .await;
}

async fn get(app: &Router, uri: &str) -> Response {
    app.clone()
        .oneshot(Request::get(uri).body(Body::empty()).unwrap())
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

fn payload(len: usize, seed: u8) -> Vec<u8> {
    (0..len)
        .map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed))
        .collect()
}

/// Write `bytes` to a temporary file and run a command on it.
fn check_with(program: &str, args: &[&str], bytes: &[u8]) -> (bool, String) {
    let file = std::env::temp_dir().join(format!("pastego-zip-test-{}.zip", std::process::id()));
    std::fs::write(&file, bytes).unwrap();
    let output = Command::new(program)
        .args(args)
        .arg(&file)
        .output()
        .unwrap_or_else(|e| panic!("{program}: {e}"));
    std::fs::remove_file(&file).ok();
    let text = String::from_utf8_lossy(&output.stdout).to_string()
        + &String::from_utf8_lossy(&output.stderr);
    (output.status.success(), text)
}

#[tokio::test]
async fn files_become_a_valid_zip() {
    let server = MockServer::start().await;
    let files = [
        ("01.jpg", payload(2000, 1)),
        ("02.jpg", payload(300_000, 2)), // several chunks
        ("audio.mp3", payload(1500, 3)),
    ];
    for (name, data) in &files {
        serve(&server, name, data.clone()).await;
    }
    let state = state_with(Config::default());
    let app = build_app(state.clone());
    let entries = files.iter().map(|(name, _)| entry(&server, name)).collect();

    let response = get(&app, &zip_url(&state, entries)).await;
    assert_eq!(response.status(), StatusCode::OK);
    let header = |name| response.headers().get(name).and_then(|v| v.to_str().ok());
    assert_eq!(header(header::CONTENT_TYPE), Some("application/zip"));
    assert_eq!(header(header::ACCEPT_RANGES), Some("none"));
    assert!(
        header(header::CONTENT_DISPOSITION)
            .unwrap()
            .contains(".zip")
    );
    assert!(header(header::CONTENT_LENGTH).is_none(), "made on the fly");
    let bytes = body_bytes(response).await.unwrap();

    // Reader 1: the zip crate (checks every CRC while reading).
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes.clone())).unwrap();
    assert_eq!(archive.len(), 3);
    for (i, (name, data)) in files.iter().enumerate() {
        let mut file = archive.by_index(i).unwrap();
        assert_eq!(file.name().unwrap(), *name);
        let mut content = Vec::new();
        file.read_to_end(&mut content).unwrap();
        assert_eq!(&content, data, "{name}");
    }
    // Reader 2: Info-ZIP `unzip -t` (what Linux/Android tools are based on).
    let (ok, text) = check_with("unzip", &["-t"], &bytes);
    assert!(ok, "{text}");
    assert!(text.contains("No errors detected"), "{text}");
    // Reader 3: Python's zipfile.
    let script = "import sys, zipfile; z = zipfile.ZipFile(sys.argv[1]); \
                  sys.exit(1 if z.testzip() else 0)";
    let (ok, text) = check_with("python3", &["-I", "-c", script], &bytes);
    assert!(ok, "{text}");
    // Reader 4 goes through the file front to back, like many Android apps:
    // Java's ZipInputStream. It refused the first version of this ZIP
    // (stored entries + data descriptors).
    if let Some(text) = streaming_check("java", &["tests/support/ZipStreamCheck.java"], &bytes) {
        assert!(text.contains("entries=3"), "{text}");
    }
}

/// Feed `bytes` to `program` on stdin. `None` when the program is not
/// installed (these readers are optional on a dev machine).
fn streaming_check(program: &str, args: &[&str], bytes: &[u8]) -> Option<String> {
    use std::io::Write;
    use std::process::Stdio;
    let mut child = match Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(_) => {
            eprintln!("{program} not installed: streaming ZIP check skipped");
            return None;
        }
    };
    child.stdin.take().unwrap().write_all(bytes).unwrap();
    let output = child.wait_with_output().unwrap();
    let text = String::from_utf8_lossy(&output.stdout).to_string()
        + &String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{program} refused the ZIP: {text}");
    Some(text)
}

#[tokio::test]
async fn first_file_refused_gives_a_normal_error() {
    let server = MockServer::start().await;
    Mock::given(path("/01.jpg"))
        .respond_with(ResponseTemplate::new(403))
        .mount(&server)
        .await;
    let state = state_with(Config::default());
    let app = build_app(state.clone());
    let response = get(&app, &zip_url(&state, vec![entry(&server, "01.jpg")])).await;
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(error_code(response).await, "UPSTREAM_BLOCKED");
}

#[tokio::test]
async fn a_missing_later_file_breaks_the_download() {
    let server = MockServer::start().await;
    serve(&server, "01.jpg", payload(1000, 1)).await;
    Mock::given(path("/02.jpg"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;
    let state = state_with(Config::default());
    let app = build_app(state.clone());
    let url = zip_url(
        &state,
        vec![entry(&server, "01.jpg"), entry(&server, "02.jpg")],
    );
    let response = get(&app, &url).await;
    assert_eq!(response.status(), StatusCode::OK);
    // Not a "valid" ZIP with one file missing: a failed download.
    assert!(body_bytes(response).await.is_err());
}

#[tokio::test]
async fn a_file_cut_short_by_the_cdn_breaks_the_download() {
    // Announces 100 000 bytes, sends 1 000, then closes.
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut request = [0u8; 4096];
            let _ = socket.read(&mut request).await;
            let _ = socket
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100000\r\n\r\n")
                .await;
            let _ = socket.write_all(&[b'x'; 1000]).await;
        }
    });
    let server = MockServer::start().await;
    serve(&server, "01.jpg", payload(1000, 1)).await;
    let state = state_with(Config::default());
    let app = build_app(state.clone());
    let broken = ZipEntry {
        name: "02.jpg".into(),
        remote: Remote {
            url: Url::parse(&format!("http://{addr}/02.jpg")).unwrap(),
            headers: vec![],
        },
    };
    let response = get(
        &app,
        &zip_url(&state, vec![entry(&server, "01.jpg"), broken]),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(body_bytes(response).await.is_err());
}

#[tokio::test]
async fn zip_size_limit() {
    let server = MockServer::start().await;
    serve(&server, "01.jpg", payload(600_000, 1)).await;
    serve(&server, "02.jpg", payload(600_000, 2)).await;
    serve(&server, "big.mp4", payload(2_000_000, 3)).await;
    let state = state_with(Config {
        max_zip_mb: 1,
        ..Config::default()
    });
    let app = build_app(state.clone());

    // Too big on its own, known from Content-Length: refused upfront.
    let response = get(&app, &zip_url(&state, vec![entry(&server, "big.mp4")])).await;
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);

    // Fine one by one, too big together: the stream breaks at the 2nd file.
    let url = zip_url(
        &state,
        vec![entry(&server, "01.jpg"), entry(&server, "02.jpg")],
    );
    let response = get(&app, &url).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(body_bytes(response).await.is_err());
}

#[tokio::test]
async fn nothing_more_is_fetched_once_the_client_leaves() {
    let server = MockServer::start().await;
    serve(&server, "01.jpg", payload(500_000, 1)).await;
    for name in ["02.jpg", "03.jpg"] {
        Mock::given(path(format!("/{name}")))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(payload(10, 0)))
            .expect(0) // checked when `server` is dropped
            .mount(&server)
            .await;
    }
    let state = state_with(Config::default());
    let app = build_app(state.clone());
    let url = zip_url(
        &state,
        ["01.jpg", "02.jpg", "03.jpg"]
            .iter()
            .map(|n| entry(&server, n))
            .collect(),
    );
    let response = get(&app, &url).await;
    let mut body = response.into_body();
    body.frame().await.unwrap().unwrap(); // the first bytes arrive…
    drop(body); // …and the phone goes away
    tokio::time::sleep(Duration::from_millis(200)).await;
}

#[tokio::test]
async fn entry_outside_the_cdn_allowlist_breaks_the_download() {
    let server = MockServer::start().await;
    serve(&server, "01.jpg", payload(100, 1)).await;
    let state = state_with(Config::default());
    let app = build_app(state.clone());
    let evil = ZipEntry {
        name: "02.jpg".into(),
        remote: Remote {
            url: Url::parse("https://evil.example/02.jpg").unwrap(),
            headers: vec![],
        },
    };
    let response = get(&app, &zip_url(&state, vec![entry(&server, "01.jpg"), evil])).await;
    assert!(body_bytes(response).await.is_err());
}

#[tokio::test]
async fn file_token_on_zip_is_rejected() {
    let state = state_with(Config::default());
    let app = build_app(state.clone());
    let job = Job::File {
        source: Source::Direct(Remote {
            url: Url::parse("http://127.0.0.1:1/x.mp4").unwrap(),
            headers: vec![],
        }),
        filename: "x.mp4".into(),
        kind: MediaKind::Video,
    };
    let response = get(&app, &format!("/zip/{}", state.tokens.issue(&job))).await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(error_code(response).await, "INVALID_TOKEN");
}
