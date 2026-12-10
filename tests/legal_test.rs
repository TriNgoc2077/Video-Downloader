//! Legal pages (M18): they print what the configuration says (email,
//! operator, limits) and the promises the code keeps.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use pastego::config::Config;
use pastego::site;
use pastego::{AppState, build_app};
use tower::ServiceExt;

async fn page(config: Config, path: &str) -> String {
    let app = build_app(AppState::new(config).unwrap());
    let response = app
        .oneshot(Request::get(path).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK, "{path}");
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    String::from_utf8(bytes.to_vec()).unwrap()
}

const LEGAL: [&str; 4] = [site::TERMS, site::PRIVACY, site::COPYRIGHT, site::CONTACT];

#[tokio::test]
async fn legal_pages_use_the_configured_email_and_show_their_date() {
    let config = || Config {
        contact_email: "phap-ly@example.org".into(),
        ..Config::default()
    };
    for path in LEGAL {
        let html = page(config(), path).await;
        assert!(
            html.contains(r#"href="mailto:phap-ly@example.org"#),
            "{path}"
        );
        assert!(!html.contains("contact@pastego.site"), "{path}");
        let updated = site::vi_date(site::page(path).updated);
        assert!(
            html.contains(&format!("Cập nhật lần cuối: {updated}")),
            "{path}"
        );
    }
}

#[tokio::test]
async fn the_operator_name_comes_from_the_configuration() {
    for path in [site::PRIVACY, site::TERMS] {
        let html = page(Config::default(), path).await;
        assert!(html.contains("<strong>PasteGo</strong>"), "{path}");
        let html = page(
            Config {
                operator_name: "Nguyễn Văn A".into(),
                ..Config::default()
            },
            path,
        )
        .await;
        assert!(html.contains("<strong>Nguyễn Văn A</strong>"), "{path}");
    }
}

#[tokio::test]
async fn the_terms_quote_the_limits_the_server_applies() {
    let config = Config {
        rate_limit_resolve_per_min: 7,
        max_streams_per_ip: 2,
        max_filesize_mb: 300,
        max_duration_secs: 1800,
        ..Config::default()
    };
    let html = page(config, site::TERMS).await;
    for needle in [
        "<strong>7 lượt phân tích link mỗi phút</strong>",
        "<strong>2 lượt tải cùng lúc</strong>",
        "<strong>300 MB</strong>",
        "<strong>30 phút</strong>",
    ] {
        assert!(html.contains(needle), "missing {needle:?}");
    }
    assert_eq!(
        pastego::extractor::select::YOUTUBE_MAX_DURATION_SECS,
        3 * 60
    );
    assert!(html.contains("(YouTube: tối đa 3 phút)"));
}

/// Each promise of the privacy page next to the constant that keeps it: if
/// one of these changes, this test fails and the page must be updated.
#[tokio::test]
async fn the_privacy_page_matches_the_code() {
    let html = page(Config::default(), site::PRIVACY).await;
    let minutes = |d: std::time::Duration| d.as_secs() / 60;
    assert_eq!(minutes(pastego::cache::CACHE_TTL), 10);
    assert!(html.contains("<strong>tối đa 10 phút</strong>"));
    assert_eq!(pastego::cache::SHORT_LINK_TTL.as_secs(), 24 * 3600);
    assert!(html.contains("<strong>tối đa 24 giờ</strong>"));
    assert_eq!(minutes(pastego::token::TOKEN_TTL), 60);
    assert!(html.contains("<strong>60 phút</strong>"));
    // The one localStorage key the scripts use.
    assert!(include_str!("../static/theme.js").contains("var KEY = 'pg-theme';"));
    assert!(html.contains("<code>pg-theme</code>"));
    for script in [
        include_str!("../static/app.js"),
        include_str!("../static/save.js"),
        include_str!("../static/install.js"),
    ] {
        assert!(
            !script.contains("localStorage"),
            "a new stored item: update the page"
        );
        assert!(!script.contains("document.cookie"));
    }
    // The two cookies (D30, D35), both set by the server: name and lifetime.
    let year = 365 * 24 * 60 * 60;
    assert_eq!(pastego::i18n::COOKIE_NAME, "pg_lang");
    assert_eq!(u64::from(pastego::i18n::COOKIE_MAX_AGE), year);
    assert_eq!(pastego::access::COOKIE_NAME, "pg_access");
    assert_eq!(pastego::access::COOKIE_MAX_AGE, year);
    assert!(html.contains("<code>pg_lang</code>") && html.contains("<code>pg_access</code>"));
    assert!(html.contains("<code>HttpOnly</code>") && html.contains("<strong>1 năm</strong>"));
    assert!(!html.contains("Không dùng cookie") && !html.contains("Không có cookie"));
    // Every platform whose preview images load straight from its servers.
    assert!(
        html.contains("<strong>TikTok, Meta (Instagram, Facebook), Google (YouTube), X</strong>")
    );
    assert!(html.contains("<strong>tối đa 7 ngày</strong>"));
    assert!(html.contains("91/2025/QH15") && html.contains("356/2025/NĐ-CP"));
}

#[tokio::test]
async fn the_copyright_page_promises_what_the_takedown_list_does() {
    let html = page(Config::default(), site::COPYRIGHT).await;
    // No timing promise for blocking: on Render the list is applied when the
    // server is updated (no volume for TAKEDOWN_FILE, D37).
    assert!(html.contains("<strong>có hiệu lực khi máy chủ được cập nhật</strong>"));
    assert!(!html.contains("Trong vòng 1 phút"));
    assert!(html.contains("<strong>tối đa 60 phút</strong>"));
    assert!(html.contains("<strong>5 ngày làm việc</strong>"));
    // The exact message the API sends for a removed post.
    let message = pastego::error::ErrorCode::ContentRemoved.user_message(pastego::i18n::Lang::Vi);
    assert!(html.contains(message.trim_end_matches('.')), "{message}");
}
