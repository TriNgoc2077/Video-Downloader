//! English + Vietnamese (M34, D35): choosing the language, the `/lang`
//! switch, and that every kind of answer comes in the chosen language.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode, header};
use axum::response::Response;
use http_body_util::BodyExt;
use pastego::config::Config;
use pastego::extractor::fake::{FakeExtractor, sample_info};
use pastego::i18n::Lang;
use pastego::platform::Platform;
use pastego::site::{self, PAGES};
use pastego::{AppState, build_app};
use serde_json::{Value, json};
use tower::ServiceExt;

const EN: (&str, &str) = ("cookie", "pg_lang=en");

fn app_with(config: Config) -> Router {
    let fake = FakeExtractor::ok(sample_info(Platform::TikTok));
    build_app(AppState::with_extractor(config, Arc::new(fake)).unwrap())
}

fn app() -> Router {
    app_with(Config::default())
}

async fn send(app: &Router, mut request: Request<Body>) -> Response {
    let peer: SocketAddr = "1.2.3.4:5000".parse().unwrap();
    request.extensions_mut().insert(ConnectInfo(peer));
    app.clone().oneshot(request).await.unwrap()
}

async fn get(app: &Router, uri: &str, headers: &[(&str, &str)]) -> Response {
    let mut request = Request::get(uri);
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    send(app, request.body(Body::empty()).unwrap()).await
}

async fn body_text(response: Response) -> String {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    String::from_utf8(bytes.to_vec()).unwrap()
}

fn header(response: &Response, name: header::HeaderName) -> &str {
    response
        .headers()
        .get(name)
        .map_or("", |v| v.to_str().unwrap())
}

fn html_lang(html: &str) -> &str {
    let rest = &html[html.find("<html lang=\"").unwrap() + 12..];
    &rest[..rest.find('"').unwrap()]
}

// ------------------------------------------------------------ choosing

#[tokio::test]
async fn the_cookie_then_the_browser_then_vietnamese() {
    let app = app();
    for (headers, lang) in [
        (vec![], "vi"),
        (vec![("accept-language", "vi-VN,vi;q=0.9")], "vi"),
        (vec![("accept-language", "en-US,vi;q=0.8")], "en"),
        (vec![EN, ("accept-language", "vi-VN")], "en"),
        (
            vec![("cookie", "pg_lang=vi"), ("accept-language", "en")],
            "vi",
        ),
        (
            vec![("cookie", "pg_lang=xx"), ("accept-language", "en")],
            "en",
        ),
    ] {
        let response = get(&app, "/", &headers).await;
        assert_eq!(
            header(&response, header::CONTENT_LANGUAGE),
            lang,
            "{headers:?}"
        );
        assert_eq!(html_lang(&body_text(response).await), lang, "{headers:?}");
    }
}

// ------------------------------------------------------------ /lang

#[tokio::test]
async fn the_switch_sets_the_cookie_and_goes_back() {
    let app = app();
    let response = get(&app, "/lang/en?next=%2Ftai-video-x", &[]).await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(header(&response, header::LOCATION), "/tai-video-x");
    let cookie = header(&response, header::SET_COOKIE);
    assert!(
        cookie.starts_with("pg_lang=en; Path=/; Max-Age=31536000; HttpOnly; SameSite=Lax"),
        "{cookie}"
    );
    assert!(!cookie.contains("Secure"), "plain-http base URL: {cookie}");
    assert_eq!(header(&response, header::CACHE_CONTROL), "no-store");

    let response = get(&app, "/lang/vi?next=/", &[]).await;
    assert!(header(&response, header::SET_COOKIE).starts_with("pg_lang=vi;"));
    assert_eq!(header(&response, header::LOCATION), "/");
}

#[tokio::test]
async fn the_cookie_is_secure_on_https() {
    let app = app_with(Config {
        public_base_url: "https://pastego.site".into(),
        ..Config::default()
    });
    let response = get(&app, "/lang/en?next=/", &[]).await;
    assert!(header(&response, header::SET_COOKIE).ends_with("; Secure"));
}

#[tokio::test]
async fn the_switch_never_leaves_the_site() {
    let app = app();
    for next in [
        "",
        "%2F%2Fevil.com",
        "https%3A%2F%2Fevil.com",
        "%2F%5Cevil.com",
        "%2F%09%2Fevil.com",
        "/%09/evil.com",
        "%2Fshare%3Ftext%3Dhello",
        "%2Fkhong-co",
    ] {
        let response = get(&app, &format!("/lang/en?next={next}"), &[]).await;
        assert_eq!(header(&response, header::LOCATION), "/", "{next:?}");
    }
    let response = get(&app, "/lang/en", &[]).await;
    assert_eq!(header(&response, header::LOCATION), "/");
}

#[tokio::test]
async fn an_unknown_language_is_a_404() {
    let response = get(&app(), "/lang/fr?next=/", &[]).await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert!(response.headers().get(header::SET_COOKIE).is_none());
}

// ------------------------------------------------------------ pages

#[tokio::test]
async fn every_page_exists_in_both_languages() {
    let app = app();
    for page in PAGES {
        let vi = body_text(get(&app, page.path, &[]).await).await;
        let en = body_text(get(&app, page.path, &[EN]).await).await;
        assert_eq!(html_lang(&vi), "vi", "{}", page.path);
        assert_eq!(html_lang(&en), "en", "{}", page.path);
        // The switch comes back to this page, and marks the language in use.
        let back = format!(r#"href="/lang/vi?next={}" hreflang="vi""#, page.path);
        assert!(en.contains(&back), "{}", page.path);
        assert!(
            en.contains(r#"hreflang="en" aria-current="true">EN</a>"#),
            "{}",
            page.path
        );
        assert!(
            vi.contains(r#"hreflang="vi" aria-current="true">VI</a>"#),
            "{}",
            page.path
        );
    }
}

#[tokio::test]
async fn the_english_frame_is_english() {
    let html = body_text(get(&app(), site::TIKTOK, &[EN]).await).await;
    for needle in [
        "Install on your phone",
        "Paste\n            </button>",
        "Get video</span>",
        r#"placeholder="Paste a TikTok link"#,
        "Other qualities",
        "PasteGo is an independent service, not affiliated with",
        "Download from other platforms",
        "<p class=\"foot-title\">Downloads</p>",
        r#"<li aria-current="page">TikTok downloader</li>"#,
    ] {
        assert!(html.contains(needle), "{needle}");
    }
    let text: Value =
        serde_json::from_str(between(&html, r#"id="pg-text">"#, "</script>")).unwrap();
    assert_eq!(
        text["paste"],
        Value::Null,
        "pg-text holds only script texts"
    );
    assert_eq!(text["busy"], "Analyzing…");
}

#[tokio::test]
async fn script_texts_in_vietnamese_are_unchanged() {
    // The texts as they were in templates/_tool.html before M34.
    let before: Value = serde_json::from_str(include_str!("fixtures/pg_text.vi.json")).unwrap();
    let html = body_text(get(&app(), "/", &[]).await).await;
    let now: Value = serde_json::from_str(between(&html, r#"id="pg-text">"#, "</script>")).unwrap();
    assert_eq!(now, before);

    let html = body_text(get(&app(), "/", &[EN]).await).await;
    let en: Value = serde_json::from_str(between(&html, r#"id="pg-text">"#, "</script>")).unwrap();
    let keys = |v: &Value| v.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
    assert_eq!(keys(&en), keys(&before));
    for (key, value) in en.as_object().unwrap() {
        let placeholders = |s: &str| {
            s.split('{')
                .skip(1)
                .map(|r| r[..r.find('}').unwrap()].to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            placeholders(value.as_str().unwrap()),
            placeholders(before[key].as_str().unwrap()),
            "{key}: same {{…}} as the Vietnamese text"
        );
    }
}

#[tokio::test]
async fn a_tag_of_the_other_language_is_not_a_304() {
    let app = app();
    let vi = get(&app, site::FAQ, &[]).await;
    let etag = header(&vi, header::ETAG).to_owned();
    let same = get(&app, site::FAQ, &[("if-none-match", &etag)]).await;
    assert_eq!(same.status(), StatusCode::NOT_MODIFIED);
    let en = get(&app, site::FAQ, &[EN, ("if-none-match", &etag)]).await;
    assert_eq!(en.status(), StatusCode::OK);
    assert_ne!(header(&en, header::ETAG), etag);
}

#[tokio::test]
async fn pages_vary_on_cookie_and_language_even_compressed() {
    let app = app();
    for headers in [vec![], vec![("accept-encoding", "gzip")]] {
        let response = get(&app, "/", &headers).await;
        let vary: Vec<String> = response
            .headers()
            .get_all(header::VARY)
            .iter()
            .flat_map(|v| {
                v.to_str()
                    .unwrap()
                    .split(',')
                    .map(|s| s.trim().to_ascii_lowercase())
                    .collect::<Vec<_>>()
            })
            .collect();
        assert!(vary.contains(&"cookie".into()), "{vary:?}");
        assert!(vary.contains(&"accept-language".into()), "{vary:?}");
        if !headers.is_empty() {
            assert_eq!(header(&response, header::CONTENT_ENCODING), "gzip");
            assert!(vary.contains(&"accept-encoding".into()), "{vary:?}");
        }
    }
}

#[tokio::test]
async fn legal_pages_say_they_are_in_vietnamese() {
    let app = app();
    let en = body_text(get(&app, site::TERMS, &[EN]).await).await;
    assert!(en.contains("This page is available in Vietnamese only."));
    assert!(en.contains(r#"<article class="guide legal" lang="vi">"#));
    let vi = body_text(get(&app, site::TERMS, &[]).await).await;
    assert!(!vi.contains("Vietnamese only"));
}

#[tokio::test]
async fn the_offline_page_speaks_both() {
    for headers in [vec![], vec![EN]] {
        let html = body_text(get(&app(), site::OFFLINE, &headers).await).await;
        assert!(html.contains("Bạn đang không có mạng") && html.contains("You are offline"));
    }
}

#[tokio::test]
async fn not_found_and_share_in_english() {
    let app = app();
    let html = body_text(get(&app, "/khong-co", &[EN]).await).await;
    assert!(html.contains("Page not found"));
    assert_eq!(html_lang(&html), "en");
    let html = body_text(get(&app, "/share?text=hello", &[EN]).await).await;
    assert!(html.contains("No Instagram, Facebook, TikTok, YouTube or X link in what was shared."));
}

// ------------------------------------------------------------ errors

async fn resolve(app: &Router, url: &str, headers: &[(&str, &str)]) -> Response {
    let mut request = Request::post("/api/resolve").header("content-type", "application/json");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    send(
        app,
        request
            .body(Body::from(json!({ "url": url }).to_string()))
            .unwrap(),
    )
    .await
}

async fn json_of(response: Response) -> Value {
    serde_json::from_str(&body_text(response).await).unwrap()
}

#[tokio::test]
async fn api_errors_follow_the_language() {
    let app = app();
    let vi = json_of(resolve(&app, "hôm nay trời đẹp", &[]).await).await;
    assert_eq!(vi["error"]["code"], "NO_LINK_FOUND");
    assert!(
        vi["error"]["message"]
            .as_str()
            .unwrap()
            .starts_with("Không tìm thấy link")
    );
    let en = json_of(resolve(&app, "nice weather", &[EN]).await).await;
    assert_eq!(en["error"]["code"], "NO_LINK_FOUND");
    assert_eq!(
        en["error"]["message"],
        "No Instagram, Facebook, TikTok, YouTube or X link in what you pasted."
    );
    let missing = json_of(get(&app, "/api/nothing", &[EN]).await).await;
    assert_eq!(
        missing["error"]["message"],
        "Nothing found. The post may have been deleted."
    );
}

#[tokio::test]
async fn an_english_429_keeps_retry_after() {
    let app = app_with(Config {
        rate_limit_resolve_per_min: 6,
        rate_limit_resolve_burst: 1,
        ..Config::default()
    });
    let link = "https://www.tiktok.com/@u/video/1";
    assert_eq!(resolve(&app, link, &[EN]).await.status(), StatusCode::OK);
    let limited = resolve(&app, link, &[EN]).await;
    assert_eq!(limited.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(!header(&limited, header::RETRY_AFTER).is_empty());
    assert!(header(&limited, header::CONTENT_TYPE).starts_with("application/json"));
    let body = json_of(limited).await;
    assert_eq!(body["error"]["code"], "RATE_LIMITED");
    assert!(
        body["error"]["message"]
            .as_str()
            .unwrap()
            .starts_with("Too many tries")
    );
}

#[tokio::test]
async fn a_broken_download_link_opened_in_the_browser_is_explained_in_english() {
    let response = get(
        &app(),
        "/dl/not-a-token",
        &[EN, ("sec-fetch-mode", "navigate")],
    )
    .await;
    assert_eq!(header(&response, header::CONTENT_LANGUAGE), "en");
    let html = body_text(response).await;
    assert!(html.contains("This download link is not valid"), "{html}");
    assert!(html.contains("Back to the home page"));
}

// ------------------------------------------------------------ scripts

/// Every text the scripts show comes from `#pg-text`: outside comments,
/// `static/*.js` hold no Vietnamese.
#[test]
fn scripts_hold_no_vietnamese_text() {
    const MARKS: &str = "àáạảãâầấậẩẫăằắặẳẵèéẹẻẽêềếệểễìíịỉĩòóọỏõôồốộổỗơờớợởỡùúụủũưừứựửữỳýỵỷỹđĐ";
    for (name, source) in [
        ("app.js", include_str!("../static/app.js")),
        ("save.js", include_str!("../static/save.js")),
        ("install.js", include_str!("../static/install.js")),
        ("theme.js", include_str!("../static/theme.js")),
        ("sw.js", include_str!("../static/sw.js")),
    ] {
        let mut in_block = false;
        for (n, line) in source.lines().enumerate() {
            let mut code = line.trim();
            if in_block {
                match code.find("*/") {
                    Some(end) => {
                        in_block = false;
                        code = &code[end + 2..];
                    }
                    None => continue,
                }
            }
            if let Some(start) = code.find("/*") {
                in_block = !code[start..].contains("*/");
                code = &code[..start];
            }
            if let Some(start) = code.find("//") {
                code = &code[..start];
            }
            assert!(
                !code.chars().any(|c| MARKS.contains(c)),
                "{name}:{}: {line}",
                n + 1
            );
        }
    }
}

#[test]
fn every_language_has_its_code() {
    assert_eq!(Lang::ALL.map(Lang::code), ["vi", "en"]);
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
    let from = text.find(start).expect(start) + start.len();
    &text[from..from + text[from..].find(end).expect(end)]
}

// ------------------------------------------------------------ long content (M35)

const VIETNAMESE_MARKS: &str =
    "àáạảãâầấậẩẫăằắặẳẵèéẹẻẽêềếệểễìíịỉĩòóọỏõôồốộổỗơờớợởỡùúụủũưừứựửữỳýỵỷỹđĐ";

/// Pages written in both languages (the legal pages stay Vietnamese, the
/// offline page says both).
const WRITTEN_TWICE: [&str; 8] = [
    site::HOME,
    site::TIKTOK,
    site::INSTAGRAM,
    site::FACEBOOK,
    site::YOUTUBE,
    site::X,
    site::INSTALL,
    site::FAQ,
];

#[tokio::test]
async fn english_pages_hold_no_vietnamese() {
    let app = app();
    for path in WRITTEN_TWICE {
        let html = body_text(get(&app, path, &[EN]).await).await;
        let main = between(&html, "<main", "</main>");
        for (n, line) in main.lines().enumerate() {
            assert!(
                !line.chars().any(|c| VIETNAMESE_MARKS.contains(c)),
                "{path} line {n}: {line}"
            );
        }
        // What a person or a link preview reads in <head>: title, meta tags,
        // JSON-LD (not the inlined CSS / theme script, which are code).
        let head = between(&html, "<head>", "<style>");
        let head = head.split("<script>").next().unwrap();
        assert!(
            !head.chars().any(|c| VIETNAMESE_MARKS.contains(c)),
            "{path}: <head> has Vietnamese: {head}"
        );
    }
}

/// `id="…"` values, in order.
fn ids(html: &str) -> Vec<&str> {
    html.split(" id=\"")
        .skip(1)
        .map(|rest| &rest[..rest.find('"').unwrap()])
        .collect()
}

#[tokio::test]
async fn both_languages_have_the_same_anchors() {
    // Links such as /cau-hoi-thuong-gap#link-het-han (error pages, app.js)
    // and /huong-dan-cai-dat#iphone must open the same answer in both.
    let app = app();
    for path in WRITTEN_TWICE {
        let vi = body_text(get(&app, path, &[]).await).await;
        let en = body_text(get(&app, path, &[EN]).await).await;
        assert_eq!(ids(&en), ids(&vi), "{path}");
    }
}
