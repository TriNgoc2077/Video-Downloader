//! Private mode: the site answers only browsers that were unlocked (D30).
//!
//! PasteGo runs for its owner only. With `ACCESS_KEY` set:
//!
//! 1. Open `/unlock?key=<ACCESS_KEY>` once per device. The server answers
//!    with a cookie ([`COOKIE_NAME`], one year) and sends you to `/`.
//! 2. Every later request must carry that cookie. Without it the answer is
//!    a bare `404`, for every path: to anyone else the site looks empty.
//!
//! Only `/healthz` and `/readyz` stay open (Render's health check and the
//! UptimeRobot ping). They say nothing about users.
//!
//! The cookie never holds the key itself, only `sha256(label ‖ key)`. So:
//! - a stolen cookie does not reveal the key;
//! - changing `ACCESS_KEY` makes every old cookie useless (revoke = change
//!   the variable, restart).
//!
//! Without `ACCESS_KEY` (development, tests) the gate is open.
//!
//! This layer runs **before** everything else, so a request that is turned
//! away never reaches the rate limits, the handlers or the logs.

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::Response;
use sha2::{Digest, Sha256};

use crate::AppState;

/// Name of the access cookie.
pub const COOKIE_NAME: &str = "pg_access";

/// How long the cookie lives: one year, in seconds.
pub const COOKIE_MAX_AGE: u64 = 365 * 24 * 60 * 60;

/// The shortest `ACCESS_KEY` accepted: guessing 32 random characters is hopeless.
pub const MIN_KEY_LEN: usize = 32;

/// Paths that answer without the cookie.
const OPEN_PATHS: &[&str] = &["/healthz", "/readyz"];

/// What the gate needs to know, made once at startup from `ACCESS_KEY`.
pub struct AccessGate {
    /// `None` = gate open (no `ACCESS_KEY`).
    secret: Option<Secret>,
}

struct Secret {
    key: String,
    /// The value the cookie must hold: hex of `sha256(label ‖ key)`.
    cookie_value: String,
}

impl AccessGate {
    pub fn new(access_key: Option<&str>) -> Self {
        Self {
            secret: access_key.map(|key| Secret {
                key: key.to_owned(),
                cookie_value: cookie_value_for(key),
            }),
        }
    }

    /// Is private mode on?
    pub fn is_on(&self) -> bool {
        self.secret.is_some()
    }
}

/// `sha256("pastego-access-v1:" ‖ key)` as hex. The label keeps this hash
/// from ever matching one made for another purpose from the same key.
fn cookie_value_for(key: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"pastego-access-v1:");
    hasher.update(key.as_bytes());
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Compare two byte strings in a time that does not depend on **where** they
/// differ. A normal `==` stops at the first different byte, so by timing many
/// tries an attacker could find the secret one character at a time.
/// (The length is not secret, so returning early on it is fine.)
fn same_secret(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |diff, (x, y)| diff | (x ^ y)) == 0
}

/// The value of cookie `name` in the request, if any.
/// `Cookie: a=1; pg_access=…; b=2` → `Some("…")`.
pub(crate) fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|line| line.split(';'))
        .find_map(|pair| {
            let (key, value) = pair.trim().split_once('=')?;
            (key == name).then_some(value)
        })
}

/// The value of query parameter `name`, still percent-encoded (a key made of
/// letters, digits, `-` and `_` never needs encoding).
fn query_param<'a>(query: Option<&'a str>, name: &str) -> Option<&'a str> {
    query?.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        (key == name).then_some(value)
    })
}

/// Middleware for every request (outermost layer, see `build_app`).
pub async fn gate(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let Some(secret) = &state.access.secret else {
        return next.run(request).await;
    };
    let path = request.uri().path();
    if OPEN_PATHS.contains(&path) {
        return next.run(request).await;
    }
    if path == "/unlock" {
        let key = query_param(request.uri().query(), "key").unwrap_or("");
        return if same_secret(key.as_bytes(), secret.key.as_bytes()) {
            unlocked(&secret.cookie_value)
        } else {
            hidden()
        };
    }
    match cookie(request.headers(), COOKIE_NAME) {
        Some(value) if same_secret(value.as_bytes(), secret.cookie_value.as_bytes()) => {
            next.run(request).await
        }
        _ => hidden(),
    }
}

/// The right key: set the cookie and go to the home page.
///
/// `303 See Other` so the address bar (and history) move to `/` and no
/// longer show the key. `no-referrer` so the key never leaves in a Referer.
fn unlocked(cookie_value: &str) -> Response {
    let cookie = format!(
        "{COOKIE_NAME}={cookie_value}; Path=/; Max-Age={COOKIE_MAX_AGE}; HttpOnly; Secure; SameSite=Lax"
    );
    let mut response = Response::new(Body::empty());
    *response.status_mut() = StatusCode::SEE_OTHER;
    let headers = response.headers_mut();
    headers.insert(header::LOCATION, HeaderValue::from_static("/"));
    headers.insert(
        header::SET_COOKIE,
        HeaderValue::from_str(&cookie).expect("cookie is plain ASCII"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    response
}

/// Anyone else: a bare 404, the same for every path. Nothing says that a
/// site, a key or a cookie exists.
fn hidden() -> Response {
    let mut response = Response::new(Body::from("Not Found"));
    *response.status_mut() = StatusCode::NOT_FOUND;
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; charset=utf-8"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert("x-robots-tag", HeaderValue::from_static("noindex"));
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_secret_compares_whole_strings() {
        assert!(same_secret(b"abc", b"abc"));
        assert!(!same_secret(b"abc", b"abd"));
        assert!(!same_secret(b"abc", b"ab"));
        assert!(same_secret(b"", b""));
    }

    #[test]
    fn cookie_value_depends_on_key_and_hides_it() {
        let a = cookie_value_for("key-one");
        assert_eq!(a.len(), 64);
        assert_eq!(a, cookie_value_for("key-one"));
        assert_ne!(a, cookie_value_for("key-two"));
        assert!(!a.contains("key-one"));
    }

    #[test]
    fn finds_the_cookie_among_others() {
        let mut headers = HeaderMap::new();
        headers.append(
            header::COOKIE,
            HeaderValue::from_static("a=1; pg_access=xyz"),
        );
        headers.append(header::COOKIE, HeaderValue::from_static("b=2"));
        assert_eq!(cookie(&headers, COOKIE_NAME), Some("xyz"));
        assert_eq!(cookie(&headers, "b"), Some("2"));
        assert_eq!(cookie(&headers, "pg"), None);
    }

    #[test]
    fn reads_query_params() {
        assert_eq!(query_param(Some("a=1&key=s3cret"), "key"), Some("s3cret"));
        assert_eq!(query_param(Some("keyx=1"), "key"), None);
        assert_eq!(query_param(None, "key"), None);
    }
}
