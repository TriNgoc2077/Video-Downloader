//! Platform pages (M19): the same paste tool as the home page, their own
//! example link, enough text of their own, and a breadcrumb.

use std::collections::HashSet;

use axum::body::Body;
use axum::http::Request;
use http_body_util::BodyExt;
use pastego::config::Config;
use pastego::site;
use pastego::{AppState, build_app};
use tower::ServiceExt;

const LANDINGS: [(&str, &str); 5] = [
    (site::TIKTOK, "Dán link TikTok"),
    (site::INSTAGRAM, "Dán link Instagram"),
    (site::FACEBOOK, "Dán link Facebook"),
    (site::YOUTUBE, "Dán link YouTube"),
    (site::X, "Dán link X"),
];

async fn html(path: &str) -> String {
    let app = build_app(AppState::new(Config::default()).unwrap());
    let response = app
        .oneshot(Request::get(path).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    String::from_utf8(bytes.to_vec()).unwrap()
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
    let from = text.find(start).expect(start) + start.len();
    &text[from..from + text[from..].find(end).expect(end)]
}

/// Visible words of `<main>`, without tags, scripts and templates.
fn words_of_main(page: &str) -> Vec<String> {
    let mut main = between(page, "<main", "</main>").to_owned();
    for (open, close) in [
        ("<script", "</script>"),
        ("<template", "</template>"),
        ("<dialog", "</dialog>"),
    ] {
        while let Some(i) = main.find(open) {
            let j = main[i..].find(close).map(|j| i + j + close.len()).unwrap();
            main.replace_range(i..j, " ");
        }
    }
    let mut text = String::new();
    let mut in_tag = false;
    for c in main.chars() {
        match c {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                text.push(' ');
            }
            c if !in_tag => text.push(c),
            _ => {}
        }
    }
    text.split_whitespace()
        .filter(|w| w.chars().any(char::is_alphabetic))
        .map(str::to_lowercase)
        .collect()
}

#[tokio::test]
async fn every_platform_page_has_the_tool_and_its_own_example() {
    let home = html("/").await;
    for (path, placeholder) in LANDINGS {
        let page = html(path).await;
        // The same tool: the ids app.js looks for, the text block, templates.
        for needle in [
            r#"id="resolve-form""#,
            r#"id="link-input""#,
            r#"id="pg-text""#,
            r#"id="pg-config""#,
            r#"<template id="tpl-result">"#,
            r#"<dialog id="save-all""#,
        ] {
            assert!(page.contains(needle), "{path}: {needle}");
        }
        assert_eq!(
            between(&page, r#"id="pg-text">"#, "</script>"),
            between(&home, r#"id="pg-text">"#, "</script>"),
            "{path}: same script text as home"
        );
        let textarea = between(&page, "<textarea", ">");
        assert!(
            textarea.contains(&format!(r#"placeholder="{placeholder}"#)),
            "{path}: {textarea}"
        );
        // The tool comes before the guide (first screen).
        assert!(
            page.find(r#"id="link-input""#) < page.find(r#"id="lay-link""#),
            "{path}"
        );
        assert!(page.contains("không liên kết với"), "{path}");
    }
}

#[tokio::test]
async fn platform_pages_have_enough_text_of_their_own() {
    let home_words: HashSet<String> = words_of_main(&html("/").await).into_iter().collect();
    let mut seen: Vec<HashSet<String>> = Vec::new();
    for (path, _) in LANDINGS {
        let words = words_of_main(&html(path).await);
        let own = words.iter().filter(|w| !home_words.contains(*w)).count();
        assert!(words.len() >= 300, "{path}: {} words", words.len());
        assert!(own >= 150, "{path}: only {own} words not on the home page");
        let set: HashSet<String> = words.into_iter().collect();
        for other in &seen {
            let shared = set.intersection(other).count() as f64 / set.len() as f64;
            assert!(
                shared < 0.8,
                "{path}: {:.0}% of its words shared with another page",
                shared * 100.0
            );
        }
        seen.push(set);
    }
}

#[tokio::test]
async fn home_links_to_every_platform_page() {
    let home = html("/").await;
    for (path, _) in LANDINGS {
        assert!(home.contains(&format!(r#"<a href="{path}">"#)), "{path}");
    }
}

#[tokio::test]
async fn platform_pages_link_to_each_other() {
    for (path, _) in LANDINGS {
        let page = html(path).await;
        let others = between(&page, r#"id="nen-tang-khac""#, "</section>");
        for (other, _) in LANDINGS.iter().filter(|(p, _)| *p != path) {
            assert!(
                others.contains(&format!(r#"href="{other}""#)),
                "{path} → {other}"
            );
        }
    }
}
