//! What makes the site installable (PWA): the web app manifest and the
//! service worker. Both live at fixed, unhashed URLs (browsers look for them
//! there) and are served with `Cache-Control: no-cache`, so a new build is
//! picked up on the next visit.

use std::sync::LazyLock;

use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Response};
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::assets::{self, CSS_CSP_SOURCE, SW_TEMPLATE, THEME_CSP_SOURCE};
use crate::security;

/// Colours used before the page itself is shown (splash screen, task switcher).
const THEME_COLOR: &str = "#6a2bf0";
const BACKGROUND_COLOR: &str = "#f5f4fe";

/// Files the service worker caches when it installs (besides `/offline`).
const PRECACHE: &[&str] = &["app.js", "icon.svg"];

static MANIFEST: LazyLock<String> = LazyLock::new(|| {
    let icon = |name: &str, sizes: &str, purpose: &str| json!({ "src": assets::url(name), "sizes": sizes, "type": "image/png", "purpose": purpose });
    json!({
        "id": "/",
        "name": "PasteGo: lưu video TikTok, Instagram, Facebook",
        "short_name": "PasteGo",
        "description": "Dán link hoặc cả tin nhắn có link để lưu video, ảnh và nhạc về điện thoại.",
        "lang": "vi",
        "dir": "ltr",
        "start_url": "/?source=pwa",
        "scope": "/",
        "display": "standalone",
        "theme_color": THEME_COLOR,
        "background_color": BACKGROUND_COLOR,
        "icons": [
            icon("icon-192.png", "192x192", "any"),
            icon("icon-512.png", "512x512", "any"),
            icon("maskable-512.png", "512x512", "maskable"),
        ],
        // "Share → PasteGo" from the Instagram / TikTok / Facebook apps
        // (Android, once installed). Apps put the link in `text` or `url`.
        "share_target": {
            "action": "/share",
            "method": "GET",
            "params": { "title": "title", "text": "text", "url": "url" }
        }
    })
    .to_string()
});

/// The worker's version: changes whenever any cached file or an inlined block changes.
fn version() -> String {
    let mut hasher = Sha256::new();
    hasher.update(CSS_CSP_SOURCE.as_bytes());
    hasher.update(THEME_CSP_SOURCE.as_bytes());
    for asset in assets::all() {
        hasher.update(asset.url.as_bytes());
    }
    hasher.finalize()[..5]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

static SERVICE_WORKER: LazyLock<String> = LazyLock::new(|| {
    let precache: Vec<&str> = PRECACHE.iter().map(|name| assets::url(name)).collect();
    SW_TEMPLATE
        .replace("'__VERSION__'", &format!("'{}'", version()))
        .replace("__PRECACHE__", &json!(precache).to_string())
});

/// `GET /manifest.webmanifest`
pub async fn manifest() -> Response {
    fixed_file(MANIFEST.as_str(), "application/manifest+json")
}

/// `GET /sw.js`
pub async fn service_worker() -> Response {
    fixed_file(SERVICE_WORKER.as_str(), "text/javascript; charset=utf-8")
}

fn fixed_file(body: &'static str, content_type: &'static str) -> Response {
    let mut response = body.into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    security::add_nosniff(headers);
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn service_worker_has_its_placeholders_filled() {
        assert!(!SERVICE_WORKER.contains("__VERSION__"));
        assert!(!SERVICE_WORKER.contains("__PRECACHE__"));
        assert!(SERVICE_WORKER.contains(assets::url("app.js")));
    }

    #[test]
    fn version_is_short_hex() {
        let v = version();
        assert_eq!(v.len(), 10);
        assert!(v.chars().all(|c| c.is_ascii_hexdigit()));
    }
}
