//! FAQ and internal links (M20): every answer has its own id, every error
//! message that links to the FAQ points at an id that exists.

use std::collections::HashSet;

use axum::body::Body;
use axum::http::Request;
use http_body_util::BodyExt;
use pastego::config::Config;
use pastego::site;
use pastego::{AppState, build_app};
use tower::ServiceExt;

async fn get(path: &str, headers: &[(&str, &str)]) -> String {
    let app = build_app(AppState::new(Config::default()).unwrap());
    let mut request = Request::get(path);
    for (k, v) in headers {
        request = request.header(*k, *v);
    }
    let response = app
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    String::from_utf8(bytes.to_vec()).unwrap()
}

/// Every `id="…"` in a page.
fn ids(html: &str) -> Vec<String> {
    html.split(" id=\"")
        .skip(1)
        .map(|rest| rest[..rest.find('"').unwrap()].to_owned())
        .collect()
}

#[tokio::test]
async fn every_answer_has_a_unique_id_and_opens_without_javascript() {
    let html = get(site::FAQ, &[]).await;
    let all = ids(&html);
    let unique: HashSet<&String> = all.iter().collect();
    assert_eq!(all.len(), unique.len(), "duplicate ids: {all:?}");
    let answers = html.matches(r#"<details class="qa" id=""#).count();
    assert!(answers >= 15, "{answers} answers");
    assert_eq!(
        answers,
        html.matches("<summary>").count(),
        "every answer has a question"
    );
    // Google no longer shows FAQ rich results for ordinary sites: no FAQPage.
    assert!(!html.contains("FAQPage"));
}

#[tokio::test]
async fn error_messages_link_to_answers_that_exist() {
    let faq: HashSet<String> = ids(&get(site::FAQ, &[]).await).into_iter().collect();
    // app.js: the FAQ_LINKS table.
    let script = include_str!("../static/app.js");
    let table = &script[script.find("const FAQ_LINKS = {").unwrap()..];
    let table = &table[..table.find("};").unwrap()];
    let targets: Vec<&str> = table
        .split(": '")
        .skip(1)
        .map(|rest| &rest[..rest.find('\'').unwrap()])
        .collect();
    assert!(targets.len() >= 8, "{targets:?}");
    for id in targets {
        assert!(faq.contains(id), "app.js links to #{id}, not in the FAQ");
    }
    assert!(script.contains("const FAQ = '/cau-hoi-thuong-gap#';"));
    assert_eq!(site::FAQ, "/cau-hoi-thuong-gap");

    // A broken download link opened in the browser: the error page links too.
    let page = get("/dl/not-a-token", &[("sec-fetch-mode", "navigate")]).await;
    assert!(
        page.contains(r#"<a href="/cau-hoi-thuong-gap#link-het-han">"#),
        "{page}"
    );
    assert!(faq.contains("link-het-han"));
}

#[tokio::test]
async fn faq_and_install_guide_link_to_each_other() {
    assert!(
        get(site::INSTALL, &[])
            .await
            .contains(r#"href="/cau-hoi-thuong-gap""#)
    );
    assert!(
        get(site::FAQ, &[])
            .await
            .contains(r#"href="/huong-dan-cai-dat""#)
    );
}

#[tokio::test]
async fn faq_links_into_other_pages_hit_existing_anchors() {
    let faq = get(site::FAQ, &[]).await;
    for link in faq.split("href=\"/").skip(1) {
        let target = &link[..link.find('"').unwrap()];
        let Some((path, anchor)) = target.split_once('#') else {
            continue;
        };
        if path.is_empty() {
            continue; // same page: covered by the first test
        }
        let page = get(&format!("/{path}"), &[]).await;
        assert!(ids(&page).iter().any(|id| id == anchor), "/{target}");
    }
}
