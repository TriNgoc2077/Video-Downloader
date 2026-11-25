//! Static files (CSS, JS, icons) compiled into the binary.
//!
//! - The stylesheet and the small theme script are **inlined** into every
//!   page, so the first paint needs no extra request. The CSP header allows
//!   each by its sha256.
//! - Every other file is served at a name that contains a hash of its
//!   content (`/static/app.3f9a1c2b7e.js`). A new build with a changed file
//!   gets a new name, so browsers may cache each name forever (`immutable`).

use std::sync::LazyLock;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use sha2::{Digest, Sha256};

/// The one stylesheet, inserted byte for byte into every page.
pub const CSS: &str = include_str!("../static/app.css");

/// CSP source that allows exactly [`CSS`]: `'sha256-<base64>'`.
pub static CSS_CSP_SOURCE: LazyLock<String> = LazyLock::new(|| csp_hash(CSS));

/// The light/dark switch, inlined into `<head>` so a saved choice applies
/// before the first paint (an external file would block it or come too late).
pub const THEME_JS: &str = include_str!("../static/theme.js");

/// CSP source that allows exactly [`THEME_JS`].
pub static THEME_CSP_SOURCE: LazyLock<String> = LazyLock::new(|| csp_hash(THEME_JS));

/// `'sha256-<base64>'` of an inline `<style>` / `<script>` body.
fn csp_hash(text: &str) -> String {
    format!("'sha256-{}'", STANDARD.encode(Sha256::digest(text)))
}

/// A static file served under `/static/`.
#[derive(Debug)]
pub struct Asset {
    /// Name in `static/` (`"app.js"`); what code asks for.
    pub name: &'static str,
    pub bytes: &'static [u8],
    pub content_type: &'static str,
    /// Public path with the content hash (`"/static/app.3f9a1c2b7e.js"`).
    pub url: String,
}

/// Every hashed file: (name, content, `Content-Type`).
/// `include_bytes!` reads the file at compile time; changing it rebuilds.
const SOURCES: &[(&str, &[u8], &str)] = &[
    (
        "app.js",
        include_bytes!("../static/app.js"),
        "text/javascript; charset=utf-8",
    ),
    (
        "save.js",
        include_bytes!("../static/save.js"),
        "text/javascript; charset=utf-8",
    ),
    (
        "install.js",
        include_bytes!("../static/install.js"),
        "text/javascript; charset=utf-8",
    ),
    (
        "icon.svg",
        include_bytes!("../static/icons/icon.svg"),
        "image/svg+xml",
    ),
    (
        "icon-192.png",
        include_bytes!("../static/icons/icon-192.png"),
        "image/png",
    ),
    (
        "icon-512.png",
        include_bytes!("../static/icons/icon-512.png"),
        "image/png",
    ),
    (
        "maskable-512.png",
        include_bytes!("../static/icons/maskable-512.png"),
        "image/png",
    ),
    (
        "apple-touch-180.png",
        include_bytes!("../static/icons/apple-touch-180.png"),
        "image/png",
    ),
    // Link preview (Open Graph / Twitter card), 1200×630.
    (
        "og-default.png",
        include_bytes!("../static/og/og-default.png"),
        "image/png",
    ),
];

/// The service worker source; `pwa.rs` fills in its version and file list.
pub const SW_TEMPLATE: &str = include_str!("../static/sw.js");

/// Hex digits of the content hash kept in file names (40 bits: plenty to
/// tell two versions of one file apart).
const HASH_HEX_LEN: usize = 10;

static ASSETS: LazyLock<Vec<Asset>> = LazyLock::new(|| {
    SOURCES
        .iter()
        .map(|&(name, bytes, content_type)| Asset {
            name,
            bytes,
            content_type,
            url: hashed_url(name, bytes),
        })
        .collect()
});

/// `"app.js"` + content → `"/static/app.3f9a1c2b7e.js"`.
fn hashed_url(name: &str, bytes: &[u8]) -> String {
    let hex: String = Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let hash = &hex[..HASH_HEX_LEN];
    match name.rsplit_once('.') {
        Some((stem, ext)) => format!("/static/{stem}.{hash}.{ext}"),
        None => format!("/static/{name}.{hash}"),
    }
}

/// Public URL of a file by its name in `static/`.
///
/// # Panics
/// If `name` is not in [`SOURCES`] — a typo in our own code, caught by the
/// page tests on the first render.
pub fn url(name: &str) -> &'static str {
    ASSETS
        .iter()
        .find(|a| a.name == name)
        .map(|a| a.url.as_str())
        .unwrap_or_else(|| panic!("unknown static asset {name:?}"))
}

/// Every hashed file (the service worker caches some of them up front).
pub fn all() -> &'static [Asset] {
    &ASSETS
}

/// The asset behind a requested file name (`"app.3f9a1c2b7e.js"`), if any.
/// An old hash (a page cached from an earlier build) finds nothing → 404.
pub fn find(file: &str) -> Option<&'static Asset> {
    ASSETS
        .iter()
        .find(|a| a.url.strip_prefix("/static/") == Some(file))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashed_url_keeps_extension_last() {
        let url = hashed_url("app.js", b"x");
        assert!(url.starts_with("/static/app."));
        assert!(url.ends_with(".js"));
        assert_eq!(url.len(), "/static/app..js".len() + HASH_HEX_LEN);
    }

    #[test]
    fn different_content_gives_different_url() {
        assert_ne!(hashed_url("app.js", b"a"), hashed_url("app.js", b"b"));
    }

    #[test]
    fn find_round_trips_every_url() {
        for asset in ASSETS.iter() {
            let file = asset.url.strip_prefix("/static/").unwrap();
            assert_eq!(find(file).unwrap().name, asset.name);
        }
        assert!(find("app.js").is_none(), "the unhashed name is not served");
    }
}
