//! `/robots.txt` and `/sitemap.xml`, built once at startup from
//! [`site::PAGES`] and `PUBLIC_BASE_URL`.
//!
//! - `robots.txt` asks crawlers not to *fetch* the machine paths (API,
//!   download links, `/share`). Blocking a fetch does not remove a page from
//!   the index; pages that must stay out of search say `noindex` instead.
//! - `sitemap.xml` lists exactly the indexable pages, with the date their
//!   content last changed.

use axum::extract::State;
use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Response};

use crate::AppState;
use crate::security;
use crate::site::{self, Site};

/// Paths crawlers have no reason to fetch. `/share` and `/offline` also say
/// `noindex`; `/share` is listed so a crawler never runs an analysis.
pub const DISALLOWED: &[&str] = &["/api/", "/dl/", "/zip/", "/thumb/", "/share"];

/// The two files, as text.
pub struct SeoFiles {
    pub robots: String,
    pub sitemap: String,
}

impl SeoFiles {
    pub fn build(site: &Site) -> Self {
        Self {
            robots: robots_txt(site),
            sitemap: sitemap_xml(site),
        }
    }
}

fn robots_txt(site: &Site) -> String {
    let mut text = String::from("User-agent: *\n");
    for path in DISALLOWED {
        text.push_str(&format!("Disallow: {path}\n"));
    }
    text.push_str(&format!("\nSitemap: {}\n", site.absolute("/sitemap.xml")));
    text
}

fn sitemap_xml(site: &Site) -> String {
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n",
    );
    for page in site::indexable() {
        xml.push_str(&format!(
            "  <url>\n    <loc>{}</loc>\n    <lastmod>{}</lastmod>\n  </url>\n",
            xml_escape(&site.absolute(page.path)),
            xml_escape(page.updated),
        ));
    }
    xml.push_str("</urlset>\n");
    xml
}

/// Escape the five characters XML gives a meaning to. Our paths are plain
/// ASCII slugs, but `PUBLIC_BASE_URL` comes from outside the code.
pub fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}

/// `GET /robots.txt`
pub async fn robots(State(state): State<AppState>) -> Response {
    text_file(state.seo.robots.clone(), "text/plain; charset=utf-8")
}

/// `GET /sitemap.xml`
pub async fn sitemap(State(state): State<AppState>) -> Response {
    text_file(state.seo.sitemap.clone(), "application/xml; charset=utf-8")
}

fn text_file(body: String, content_type: &'static str) -> Response {
    let mut response = body.into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    // Changes only with a new build or config: an hour is plenty.
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=3600"),
    );
    security::add_nosniff(headers);
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_xml() {
        assert_eq!(
            xml_escape(r#"a&b<c>"d"'e"#),
            "a&amp;b&lt;c&gt;&quot;d&quot;&apos;e"
        );
        assert_eq!(xml_escape("/huong-dan-cai-dat"), "/huong-dan-cai-dat");
    }
}
