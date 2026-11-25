//! Security headers for HTML pages (system-design §13).
//!
//! The Content-Security-Policy tells the browser which sources a page may
//! load from. If an attacker ever got text like `<script>…</script>` into a
//! page, the browser would refuse to run it: only our own `/static/…`
//! scripts and our two inlined blocks (stylesheet + theme script, by hash)
//! are allowed.

use std::sync::LazyLock;

use axum::http::header::{self, HeaderMap, HeaderName, HeaderValue};

use crate::assets::{CSS_CSP_SOURCE, THEME_CSP_SOURCE};
use crate::stream::CDN_DOMAINS;

/// The full CSP for pages, built once.
///
/// `img-src` lists the same CDN domains our downloads may come from
/// ([`CDN_DOMAINS`]), because thumbnails are shown straight from the CDN.
/// One list, so the two can never drift apart.
pub static CSP: LazyLock<String> = LazyLock::new(|| {
    let cdn_images: String = CDN_DOMAINS
        .iter()
        .map(|d| format!(" https://*.{d}"))
        .collect();
    [
        "default-src 'self'".to_owned(),
        format!("script-src 'self' {}", *THEME_CSP_SOURCE),
        format!("style-src {}", *CSS_CSP_SOURCE),
        format!("img-src 'self' data: blob:{cdn_images}"),
        "connect-src 'self'".to_owned(),
        "media-src 'self' blob:".to_owned(),
        "worker-src 'self'".to_owned(),
        "manifest-src 'self'".to_owned(),
        "object-src 'none'".to_owned(),
        "base-uri 'none'".to_owned(),
        "form-action 'self'".to_owned(),
        "frame-ancestors 'none'".to_owned(),
    ]
    .join("; ")
});

const PERMISSIONS_POLICY: &str = "camera=(), microphone=(), geolocation=(), payment=(), usb=()";

/// Add the page headers to a response.
pub fn add_page_headers(headers: &mut HeaderMap) {
    let csp = HeaderValue::from_str(&CSP).expect("CSP is plain ASCII");
    headers.insert(header::CONTENT_SECURITY_POLICY, csp);
    // Thumbnails come from other sites: do not tell them which page asked.
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    add_nosniff(headers);
    headers.insert(
        HeaderName::from_static("permissions-policy"),
        HeaderValue::from_static(PERMISSIONS_POLICY),
    );
}

/// "Trust our `Content-Type`, never guess it" — for every file we serve.
pub fn add_nosniff(headers: &mut HeaderMap) {
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csp_allows_cdn_thumbnails_and_nothing_inline() {
        assert!(CSP.contains("img-src 'self' data: blob: https://*.fbcdn.net"));
        assert!(CSP.contains("https://*.tiktokcdn.com"));
        assert!(CSP.contains("style-src 'sha256-"));
        assert!(!CSP.contains("unsafe-inline"));
        assert!(!CSP.contains("unsafe-eval"));
    }
}
