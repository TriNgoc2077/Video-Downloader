//! Search-engine groundwork (M17): every page of `site::PAGES` has the tags
//! it needs, `robots.txt` / `sitemap.xml` say exactly what they should, and
//! the rendered pages are served from the startup cache with an `ETag`.

use std::collections::HashSet;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use axum::response::Response;
use http_body_util::BodyExt;
use pastego::config::Config;
use pastego::i18n::Lang;
use pastego::site::{self, PAGES};
use pastego::{AppState, build_app};
use tower::ServiceExt;

const BASE: &str = "https://pastego.site";

fn config(base: &str) -> Config {
    Config {
        public_base_url: base.to_owned(),
        ..Config::default()
    }
}

fn app_with(base: &str) -> Router {
    build_app(AppState::new(config(base)).unwrap())
}

async fn get_from(app: &Router, uri: &str, headers: &[(&str, &str)]) -> Response {
    let mut request = Request::get(uri);
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    app.clone()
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

/// The text between the first `start` and the next `end`, if any.
fn between<'a>(haystack: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let from = haystack.find(start)? + start.len();
    let len = haystack[from..].find(end)?;
    Some(&haystack[from..from + len])
}

/// The `content` of `<meta {attr}="{name}" content="…">`.
fn meta<'a>(html: &'a str, attr: &str, name: &str) -> Option<&'a str> {
    between(html, &format!(r#"<meta {attr}="{name}" content=""#), "\"")
}

/// Undo askama's HTML escaping (the few characters it touches).
fn unescape(text: &str) -> String {
    text.replace("&#x27;", "'")
        .replace("&#39;", "'")
        .replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

// ------------------------------------------------------------- every page (E2)

#[tokio::test]
async fn every_site_page_has_its_title_description_and_one_h1() {
    let app = app_with(BASE);
    for lang in Lang::ALL {
        let cookie = format!("pg_lang={}", lang.code());
        let mut titles = HashSet::new();
        let mut descriptions = HashSet::new();
        for page in PAGES {
            let response = get_from(&app, page.path, &[("cookie", &cookie)]).await;
            assert_eq!(response.status(), StatusCode::OK, "{}", page.path);
            let html = text(response).await;
            assert!(
                html.starts_with(&format!("<!doctype html>\n<html lang=\"{}\">", lang.code())),
                "{}",
                page.path
            );

            let title = unescape(between(&html, "<title>", "</title>").unwrap());
            assert_eq!(title, page.title.get(lang), "{}", page.path);
            let description = unescape(meta(&html, "name", "description").unwrap());
            assert_eq!(description, page.description.get(lang), "{}", page.path);

            // Characters, not bytes: Vietnamese marks take 2–3 bytes each.
            let title_len = page.title.get(lang).chars().count();
            assert!(
                title_len <= 60,
                "{}: title is {title_len} characters",
                page.path
            );
            let len = page.description.get(lang).chars().count();
            assert!(
                (70..=160).contains(&len),
                "{}: description is {len} characters",
                page.path
            );
            assert!(
                titles.insert(page.title.get(lang)),
                "{}: duplicate title",
                page.path
            );
            assert!(
                descriptions.insert(page.description.get(lang)),
                "{}: duplicate description",
                page.path
            );
            assert_eq!(html.matches("<h1").count(), 1, "{}: one <h1>", page.path);
        }
    }
}

#[tokio::test]
async fn indexable_pages_have_canonical_open_graph_and_json_ld() {
    let app = app_with(BASE);
    for (lang, locale) in [(Lang::Vi, "vi_VN"), (Lang::En, "en_US")] {
        let cookie = format!("pg_lang={}", lang.code());
        for page in site::indexable() {
            let html = text(get_from(&app, page.path, &[("cookie", &cookie)]).await).await;
            let url = format!("{BASE}{}", page.path);

            let canonical = between(&html, r#"<link rel="canonical" href=""#, "\"").unwrap();
            assert_eq!(canonical, url, "{}", page.path);
            assert!(!html.contains("noindex"), "{}", page.path);

            assert_eq!(meta(&html, "property", "og:url"), Some(url.as_str()));
            assert_eq!(meta(&html, "property", "og:locale"), Some(locale));
            assert_eq!(meta(&html, "property", "og:type"), Some("website"));
            assert_eq!(
                meta(&html, "property", "og:title").map(unescape).as_deref(),
                Some(page.title.get(lang))
            );
            assert!(meta(&html, "property", "og:description").is_some());
            assert_eq!(
                meta(&html, "name", "twitter:card"),
                Some("summary_large_image")
            );

            // The share image is absolute, on our own base URL, and served.
            let image = meta(&html, "property", "og:image").unwrap();
            let path = image.strip_prefix(BASE).expect("absolute og:image");
            assert!(path.starts_with("/static/og-default."), "{image}");
            let response = get_from(&app, path, &[]).await;
            assert_eq!(response.status(), StatusCode::OK);
            assert_eq!(header_of(&response, &header::CONTENT_TYPE), "image/png");

            // Every JSON-LD block parses, and sub-pages carry a breadcrumb that
            // matches the one shown on the page.
            let blocks: Vec<serde_json::Value> = html
                .split(r#"<script type="application/ld+json">"#)
                .skip(1)
                .map(|rest| serde_json::from_str(&rest[..rest.find("</script>").unwrap()]).unwrap())
                .collect();
            assert!(!blocks.is_empty(), "{}: no JSON-LD", page.path);
            for block in &blocks {
                assert_eq!(block["@context"], "https://schema.org");
            }
            if page.path == site::HOME {
                let app_ld = &blocks[0];
                assert_eq!(app_ld["@type"], "WebApplication");
                assert_eq!(app_ld["url"], format!("{BASE}/"));
                assert_eq!(app_ld["offers"]["price"], "0");
                assert_eq!(app_ld["inLanguage"], lang.code());
                assert!(
                    app_ld.get("aggregateRating").is_none(),
                    "never invent ratings"
                );
                assert!(!html.contains(r#"class="crumbs""#));
            } else {
                let crumbs = blocks
                    .iter()
                    .find(|b| b["@type"] == "BreadcrumbList")
                    .unwrap_or_else(|| panic!("{}: no BreadcrumbList", page.path));
                let items = crumbs["itemListElement"].as_array().unwrap();
                assert_eq!(items.last().unwrap()["item"], url);
                assert_eq!(items.last().unwrap()["name"], page.name.get(lang));
                assert!(html.contains(&format!(
                    r#"<li aria-current="page">{}</li>"#,
                    page.name.get(lang)
                )));
            }
        }
    }
}

#[tokio::test]
async fn noindex_pages_have_no_canonical_or_open_graph() {
    let app = app_with(BASE);
    let share = "/share?text=https%3A%2F%2Fvt.tiktok.com%2FZSa1b2%2F";
    let noindex: Vec<&str> = PAGES
        .iter()
        .filter(|p| !p.indexable)
        .map(|p| p.path)
        .chain([share, "/khong-co"])
        .collect();
    assert!(noindex.contains(&"/offline"));
    for path in noindex {
        let html = text(get_from(&app, path, &[]).await).await;
        assert!(
            html.contains(r#"<meta name="robots" content="noindex">"#),
            "{path}"
        );
        assert!(!html.contains("rel=\"canonical\""), "{path}");
        assert!(!html.contains("og:url"), "{path}");
        assert!(!html.contains("application/ld+json"), "{path}");
    }
}

#[tokio::test]
async fn changing_the_base_url_changes_every_absolute_link() {
    let app = app_with("http://127.0.0.1:8092");
    let html = text(get_from(&app, site::INSTALL, &[]).await).await;
    assert!(
        html.contains(r#"<link rel="canonical" href="http://127.0.0.1:8092/huong-dan-cai-dat">"#)
    );
    assert!(html.contains(r#"content="http://127.0.0.1:8092/static/og-default."#));
    assert!(!html.contains("pastego.site"));
    let robots = text(get_from(&app, "/robots.txt", &[]).await).await;
    assert!(robots.contains("Sitemap: http://127.0.0.1:8092/sitemap.xml"));
    let sitemap = text(get_from(&app, "/sitemap.xml", &[]).await).await;
    assert!(sitemap.contains("<loc>http://127.0.0.1:8092/</loc>"));
    assert!(!sitemap.contains("pastego.site"));
}

/// The domain lives in `PUBLIC_BASE_URL` only: no template writes it.
#[test]
fn templates_never_hard_code_the_domain() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("templates");
    let mut stack = vec![dir];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let html = std::fs::read_to_string(&path).unwrap();
            for needle in ["pastego.site", "localhost", "http://", "https://pastego"] {
                assert!(!html.contains(needle), "{}: {needle}", path.display());
            }
        }
    }
}

// ------------------------------------------------------- site list ↔ routes

/// Every route written by hand in `build_app` is either a machine path or a
/// page that is deliberately left out of the site list. A new page must go
/// into `site::PAGES` (which routes it), or this test fails.
#[test]
fn every_hand_written_route_is_known() {
    let source = include_str!("../src/lib.rs");
    let known = [
        "/share",
        "/lang/{code}",
        "/robots.txt",
        "/sitemap.xml",
        "/manifest.webmanifest",
        "/sw.js",
        "/static/{file}",
        "/api/resolve",
        "/dl/{token}",
        "/zip/{token}",
        "/healthz",
        "/readyz",
    ];
    let routes: Vec<&str> = source
        .split(".route(\"")
        .skip(1)
        .map(|rest| &rest[..rest.find('"').unwrap()])
        .collect();
    assert!(routes.len() >= known.len(), "{routes:?}");
    for route in routes {
        assert!(
            known.contains(&route),
            "{route} is routed by hand: add it to site::PAGES (or here if it is not a page)"
        );
    }
}

// ------------------------------------------------------------ robots + sitemap (E3)

#[tokio::test]
async fn robots_txt_blocks_machine_paths_and_points_at_the_sitemap() {
    let app = app_with(BASE);
    let response = get_from(&app, "/robots.txt", &[]).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        header_of(&response, &header::CONTENT_TYPE),
        "text/plain; charset=utf-8"
    );
    assert_eq!(
        header_of(&response, &header::CACHE_CONTROL),
        "public, max-age=3600"
    );
    assert_eq!(
        text(response).await,
        "User-agent: *\n\
         Disallow: /api/\n\
         Disallow: /dl/\n\
         Disallow: /zip/\n\
         Disallow: /thumb/\n\
         Disallow: /share\n\
         \n\
         Sitemap: https://pastego.site/sitemap.xml\n"
    );
}

#[tokio::test]
async fn sitemap_lists_exactly_the_indexable_pages() {
    let app = app_with(BASE);
    let response = get_from(&app, "/sitemap.xml", &[]).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        header_of(&response, &header::CONTENT_TYPE),
        "application/xml; charset=utf-8"
    );
    let xml = text(response).await;
    assert!(xml.starts_with(r#"<?xml version="1.0" encoding="UTF-8"?>"#));
    assert!(xml.contains(r#"<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">"#));
    assert!(xml.trim_end().ends_with("</urlset>"));

    // Well formed enough: every <url> holds one <loc> and one <lastmod>.
    let entries: Vec<&str> = xml.split("<url>").skip(1).collect();
    let mut locs = HashSet::new();
    for entry in &entries {
        let entry = &entry[..entry.find("</url>").expect("closed <url>")];
        assert_eq!(entry.matches("<loc>").count(), 1);
        assert_eq!(entry.matches("<lastmod>").count(), 1);
        locs.insert(between(entry, "<loc>", "</loc>").unwrap().to_owned());
    }
    let expected: HashSet<String> = site::indexable()
        .map(|p| format!("{BASE}{}", p.path))
        .collect();
    assert_eq!(locs, expected);
    for path in ["/share", "/offline"] {
        assert!(!xml.contains(&format!("{BASE}{path}<")), "{path}");
    }
    let install = site::page(site::INSTALL);
    assert!(xml.contains(&format!(
        "<loc>{BASE}{}</loc>\n    <lastmod>{}</lastmod>",
        install.path, install.updated
    )));
}

// ---------------------------------------------------------------- footer

#[tokio::test]
async fn footer_links_only_to_pages_that_exist_and_says_we_are_independent() {
    let app = app_with(BASE);
    for path in ["/", site::INSTALL, "/khong-co", "/offline"] {
        let html = text(get_from(&app, path, &[]).await).await;
        let footer = between(&html, r#"<footer class="foot">"#, "</footer>").unwrap();
        assert!(
            footer.contains(
                "không liên kết với Meta, TikTok / ByteDance, YouTube / Google hay X Corp."
            ),
            "{path}"
        );
        for link in footer.split("href=\"").skip(1) {
            let target = &link[..link.find('"').unwrap()];
            assert!(
                PAGES.iter().any(|p| p.path == target && p.indexable),
                "{path}: footer links to {target}"
            );
        }
    }
}

// ------------------------------------------------------------ page cache

#[tokio::test]
async fn site_pages_carry_an_etag_and_answer_304_when_unchanged() {
    let app = app_with(BASE);
    for page in PAGES {
        let response = get_from(&app, page.path, &[]).await;
        let etag = header_of(&response, &header::ETAG).to_owned();
        assert!(etag.starts_with("W/\""), "{}: {etag:?}", page.path);
        assert_eq!(header_of(&response, &header::CACHE_CONTROL), "no-cache");

        // Same version, asked with compression: still a bare 304.
        let response = get_from(
            &app,
            page.path,
            &[("If-None-Match", &etag), ("Accept-Encoding", "gzip")],
        )
        .await;
        assert_eq!(response.status(), StatusCode::NOT_MODIFIED, "{}", page.path);
        assert_eq!(header_of(&response, &header::ETAG), etag);
        assert_eq!(header_of(&response, &header::CACHE_CONTROL), "no-cache");
        assert_eq!(header_of(&response, &header::CONTENT_ENCODING), "");
        assert!(text(response).await.is_empty());

        // An older version (or none): the full page.
        let response = get_from(&app, page.path, &[("If-None-Match", "W/\"0000\"")]).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert!(text(response).await.starts_with("<!doctype html>"));
    }
}

#[tokio::test]
async fn the_cached_copy_is_what_is_served() {
    let state = AppState::new(config(BASE)).unwrap();
    let cached = state
        .pages
        .html(site::INSTALL, Lang::Vi)
        .unwrap()
        .to_owned();
    let app = build_app(state);
    assert_eq!(text(get_from(&app, site::INSTALL, &[]).await).await, cached);
}

#[tokio::test]
async fn share_is_rendered_per_request_without_an_etag() {
    let app = app_with(BASE);
    let response = get_from(
        &app,
        "/share?text=https%3A%2F%2Fvt.tiktok.com%2FZSa1b2%2F",
        &[],
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(header_of(&response, &header::ETAG), "");
    assert!(
        text(response)
            .await
            .contains(">https://vt.tiktok.com/ZSa1b2/</textarea>")
    );
}
