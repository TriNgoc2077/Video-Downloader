//! The pages of [`site::PAGES`], rendered once at startup.
//!
//! Their HTML does not depend on the request (only on the build and the
//! configuration), so there is no reason to render them again for every
//! visitor: this is what a "static site generator" does, done in memory when
//! the server starts.
//!
//! Each copy carries an `ETag` (a hash of its bytes). A browser coming back
//! sends it in `If-None-Match`; if it still matches, the answer is a bodiless
//! `304 Not Modified` and the browser uses its own copy. The tag is *weak*
//! (`W/"…"`): the compression layer may send the same page gzip'ed or not,
//! and a strong tag would promise identical bytes.

use std::collections::HashMap;

use axum::body::Bytes;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use sha2::{Digest, Sha256};

use crate::i18n::Lang;
use crate::routes::pages::{
    add_html_headers, html_response, render_site_page, set_content_language,
};
use crate::site::{self, Site};

/// One rendered page.
struct Cached {
    html: Bytes,
    etag: HeaderValue,
}

/// All pages of [`site::PAGES`], in each language, keyed by (path, language).
pub struct PageCache {
    pages: HashMap<(&'static str, Lang), Cached>,
}

impl PageCache {
    /// Render every page.
    ///
    /// # Panics
    /// If a template fails to render: a bug in our templates, so the server
    /// should refuse to start rather than serve 500s (the tests build an
    /// `AppState`, so they catch it first).
    pub fn build(site: &Site) -> Self {
        let pages = site::PAGES
            .iter()
            .flat_map(|page| Lang::ALL.map(|lang| (page, lang)))
            .map(|(page, lang)| {
                let html = render_site_page(site, page, lang)
                    .unwrap_or_else(|e| panic!("rendering {} ({lang:?}): {e}", page.path));
                // Each language has its own tag, so a tag from the other
                // language never gets a `304` (it is another document).
                let etag = etag_of(html.as_bytes());
                (
                    (page.path, lang),
                    Cached {
                        html: Bytes::from(html),
                        etag,
                    },
                )
            })
            .collect();
        Self { pages }
    }

    /// The answer for `path`: `200` with the page, or `304` when the request's
    /// `If-None-Match` already names this version. `None` if not a site page.
    pub fn respond(&self, path: &str, lang: Lang, request: &HeaderMap) -> Option<Response> {
        let page = self.pages.get(&(static_path(path)?, lang))?;
        let mut response = if matches_etag(request, &page.etag) {
            let mut response = StatusCode::NOT_MODIFIED.into_response();
            add_html_headers(response.headers_mut());
            response
        } else {
            // `Bytes` is reference-counted: cloning does not copy the page.
            html_response(StatusCode::OK, page.html.clone())
        };
        let headers = response.headers_mut();
        headers.insert(header::ETAG, page.etag.clone());
        set_content_language(headers, lang);
        Some(response)
    }

    /// The rendered HTML of `path` in `lang` (tests).
    pub fn html(&self, path: &str, lang: Lang) -> Option<&str> {
        self.pages
            .get(&(static_path(path)?, lang))
            .and_then(|p| std::str::from_utf8(&p.html).ok())
    }
}

/// The `&'static str` of [`site::PAGES`] equal to `path`, if any.
///
/// The keys hold `&'static str`; a tuple key cannot be looked up with a
/// shorter-lived `&str` (unlike a plain `&str` key, which `HashMap::get`
/// accepts through `Borrow`), so we find our own copy of the path first.
fn static_path(path: &str) -> Option<&'static str> {
    site::PAGES.iter().find(|p| p.path == path).map(|p| p.path)
}

/// `W/"<first 16 hex digits of sha256>"`.
fn etag_of(bytes: &[u8]) -> HeaderValue {
    let hex: String = Sha256::digest(bytes)[..8]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    HeaderValue::from_str(&format!("W/\"{hex}\"")).expect("ASCII")
}

/// Does `If-None-Match` name `etag`? The header may hold a list
/// (`"a", W/"b"`) or `*` (any version), and `If-None-Match` always compares
/// weakly: `W/"x"` and `"x"` are the same version.
fn matches_etag(request: &HeaderMap, etag: &HeaderValue) -> bool {
    let ours = strip_weak(etag.to_str().unwrap_or_default());
    request
        .get_all(header::IF_NONE_MATCH)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .map(str::trim)
        .any(|tag| tag == "*" || strip_weak(tag) == ours)
}

fn strip_weak(tag: &str) -> &str {
    tag.strip_prefix("W/").unwrap_or(tag)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(value: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(header::IF_NONE_MATCH, HeaderValue::from_str(value).unwrap());
        headers
    }

    #[test]
    fn etag_is_weak_and_follows_the_content() {
        let a = etag_of(b"a");
        assert!(a.to_str().unwrap().starts_with("W/\""));
        assert_eq!(a.len(), "W/\"\"".len() + 16);
        assert_ne!(a, etag_of(b"b"));
        assert_eq!(a, etag_of(b"a"));
    }

    #[test]
    fn if_none_match_forms() {
        let tag = HeaderValue::from_static("W/\"0123456789abcdef\"");
        for yes in [
            "W/\"0123456789abcdef\"",
            "\"0123456789abcdef\"",
            "\"other\", W/\"0123456789abcdef\"",
            "*",
        ] {
            assert!(matches_etag(&request(yes), &tag), "{yes}");
        }
        for no in ["W/\"fedcba9876543210\"", "\"\"", "0123456789abcdef"] {
            assert!(!matches_etag(&request(no), &tag), "{no}");
        }
        assert!(!matches_etag(&HeaderMap::new(), &tag));
    }
}
