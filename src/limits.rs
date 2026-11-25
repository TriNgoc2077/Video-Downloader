//! Protection against abuse (system-design §13).
//!
//! - **Who is asking?** [`identify`] works out the client's IP address. The
//!   `X-Forwarded-For` header is believed **only** when the request comes from
//!   our own reverse proxy (`TRUSTED_PROXIES`); anyone else could write
//!   anything in it.
//! - **`/api/resolve`**: at most `RATE_LIMIT_RESOLVE_PER_MIN` per minute per
//!   client, with a burst of `RATE_LIMIT_RESOLVE_BURST` ([`limit_resolve`]).
//! - **`/dl`, `/zip`**: at most `MAX_STREAMS_PER_IP` downloads at the same time
//!   per client ([`limit_streams`]).
//!
//! "Per client" = per IPv4 address, or per IPv6 **/64** network: one home or
//! phone gets a whole /64 and can pick a new address in it at will.
//!
//! **Logs never hold an IP** (privacy page): [`LogTag`] turns it into a short
//! keyed hash. Addresses live only in memory, in the counters below.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv6Addr, SocketAddr};
use std::num::NonZeroU32;
use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::{HeaderMap, HeaderValue, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use futures_util::StreamExt;
use governor::clock::{Clock, DefaultClock};
use governor::{DefaultKeyedRateLimiter, Quota, RateLimiter};
use sha2::{Digest, Sha256};

use crate::AppState;
use crate::config::Config;
use crate::error::{AppError, ErrorCode};

/// Above this many remembered clients, forget the ones that are back to a full quota.
const CLEANUP_ABOVE: usize = 10_000;
/// `Retry-After` for "too many downloads at once": a download usually ends soon.
const STREAMS_RETRY_AFTER_SECS: u64 = 10;

/// The client a request comes from, as decided by [`identify`]. Stored in the
/// request so later middleware and handlers can read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientIp(pub IpAddr);

/// The client's address: the socket peer, or — only when the peer is a trusted
/// proxy — the right-most untrusted address in `X-Forwarded-For`.
///
/// Why right-most: a proxy *appends* the address it sees. A client sending
/// `X-Forwarded-For: 6.6.6.6` arrives as `6.6.6.6, <real address>`; the
/// left-most entry is whatever the client chose to write.
pub fn client_ip(peer: IpAddr, headers: &HeaderMap, trusted: &[IpAddr]) -> IpAddr {
    let peer = peer.to_canonical();
    let is_trusted = |ip: &IpAddr| trusted.iter().any(|t| t.to_canonical() == *ip);
    if !is_trusted(&peer) {
        return peer;
    }
    // Every X-Forwarded-For header, every comma-separated entry, in order.
    let mut chain: Vec<&str> = headers
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    let mut leftmost = None;
    while let Some(entry) = chain.pop() {
        let Ok(ip) = entry.parse::<IpAddr>() else {
            return peer; // garbage in the chain: trust nothing in it
        };
        let ip = ip.to_canonical();
        if !is_trusted(&ip) {
            return ip;
        }
        leftmost = Some(ip);
    }
    // Only trusted addresses (e.g. a request made by the proxy itself).
    leftmost.unwrap_or(peer)
}

/// What limits are counted on: an IPv4 address, or an IPv6 /64 network.
pub fn limit_key(ip: IpAddr) -> IpAddr {
    match ip.to_canonical() {
        IpAddr::V6(v6) => {
            let network = u128::from(v6) & !((1u128 << 64) - 1);
            IpAddr::V6(Ipv6Addr::from(network))
        }
        v4 => v4,
    }
}

/// How a client appears in the logs: `client=3f9a1c2b7e04`.
///
/// `sha256(key ‖ address)`, first 12 hex digits. The key is random and made
/// at startup, never stored, so:
/// - within one run, the same client always gets the same tag (enough to see
///   "one client hit the limit 40 times");
/// - nobody can go back from a tag to the address, even by trying all 2³²
///   IPv4 addresses, without the key;
/// - after a restart, tags change: old logs cannot be matched with new ones.
pub struct LogTag {
    key: [u8; 32],
    /// `LOG_CLIENT_IP`: debugging only, writes the address itself.
    raw: bool,
}

impl LogTag {
    pub fn new(raw: bool) -> Self {
        Self {
            key: crate::token::TokenKey::random_bytes(),
            raw,
        }
    }

    /// The tag for `ip` (or the address itself when `LOG_CLIENT_IP` is on).
    pub fn of(&self, ip: IpAddr) -> String {
        if self.raw {
            return ip.to_string();
        }
        let mut hasher = Sha256::new();
        hasher.update(self.key);
        match ip.to_canonical() {
            IpAddr::V4(v4) => hasher.update(v4.octets()),
            IpAddr::V6(v6) => hasher.update(v6.octets()),
        }
        hasher.finalize()[..6]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }
}

/// The counters behind the limits. One per server, shared.
pub struct RequestLimits {
    resolve: DefaultKeyedRateLimiter<IpAddr>,
    streams: Arc<Mutex<HashMap<IpAddr, usize>>>,
    max_streams: usize,
    trusted_proxies: Vec<IpAddr>,
    /// For log lines (never the address itself).
    pub tags: LogTag,
}

impl RequestLimits {
    pub fn new(config: &Config) -> Self {
        // `Config` refuses 0, so these never fall back in practice.
        let rate = NonZeroU32::new(config.rate_limit_resolve_per_min).unwrap_or(NonZeroU32::MIN);
        let burst = NonZeroU32::new(config.rate_limit_resolve_burst).unwrap_or(NonZeroU32::MIN);
        Self {
            resolve: RateLimiter::keyed(Quota::per_minute(rate).allow_burst(burst)),
            streams: Arc::default(),
            max_streams: config.max_streams_per_ip,
            trusted_proxies: config.trusted_proxies.clone(),
            tags: LogTag::new(config.log_client_ip),
        }
    }

    /// Count one resolve request. `Err(seconds)` = over the limit, retry after that.
    fn check_resolve(&self, key: IpAddr) -> Result<(), u64> {
        if self.resolve.len() > CLEANUP_ABOVE {
            self.resolve.retain_recent();
        }
        self.resolve.check_key(&key).map_err(|not_until| {
            let wait = not_until.wait_time_from(DefaultClock::default().now());
            wait.as_secs_f64().ceil().max(1.0) as u64
        })
    }

    /// Take one download slot for `key`, or `None` if all are in use.
    fn take_stream(&self, key: IpAddr) -> Option<StreamSlot> {
        let mut counts = self.streams.lock().expect("lock never poisoned");
        let count = counts.entry(key).or_insert(0);
        if *count >= self.max_streams {
            return None;
        }
        *count += 1;
        Some(StreamSlot {
            counts: self.streams.clone(),
            key,
        })
    }

    /// Downloads currently running for `ip` (for tests and logs).
    pub fn streams_of(&self, ip: IpAddr) -> usize {
        let counts = self.streams.lock().expect("lock never poisoned");
        counts.get(&limit_key(ip)).copied().unwrap_or(0)
    }
}

/// One taken download slot. Dropping it gives the slot back.
struct StreamSlot {
    counts: Arc<Mutex<HashMap<IpAddr, usize>>>,
    key: IpAddr,
}

impl Drop for StreamSlot {
    fn drop(&mut self) {
        let mut counts = self.counts.lock().expect("lock never poisoned");
        if let Some(count) = counts.get_mut(&self.key) {
            *count -= 1;
            if *count == 0 {
                counts.remove(&self.key); // keep the map small
            }
        }
    }
}

/// Middleware for every request: decide the client address and store it.
///
/// `ConnectInfo` (the socket address) is always there in the real server
/// (`main.rs`). In-memory tests may lack it: then every request counts as
/// one shared, unspecified client — still limited, never skipped.
pub async fn identify(State(state): State<AppState>, mut request: Request, next: Next) -> Response {
    let peer = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|info| info.0.ip())
        .unwrap_or(IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED));
    let ip = client_ip(peer, request.headers(), &state.limits.trusted_proxies);
    // Off unless RUST_LOG asks for it (scripts/phone-tunnel.sh does, with
    // LOG_CLIENT_IP, to check that the phone's own IP comes through the
    // tunnel). Never the path: for a download it is the token.
    let tags = &state.limits.tags;
    tracing::trace!(peer = %tags.of(peer), client = %tags.of(ip), "client identified");
    request.extensions_mut().insert(ClientIp(ip));
    next.run(request).await
}

fn client_of(request: &Request) -> IpAddr {
    request
        .extensions()
        .get::<ClientIp>()
        .map(|c| c.0)
        .unwrap_or(IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED))
}

/// Middleware for `/api/resolve`. Runs before the body is read, so broken
/// requests count too.
pub async fn limit_resolve(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Response {
    let key = limit_key(client_of(&request));
    match state.limits.check_resolve(key) {
        Ok(()) => next.run(request).await,
        Err(retry_after) => {
            tracing::info!(client = %state.limits.tags.of(key), retry_after, "resolve rate limit");
            too_many(ErrorCode::RateLimited, retry_after)
        }
    }
}

/// Middleware for `/dl` and `/zip`: hold a slot for as long as the download
/// body is being sent.
pub async fn limit_streams(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Response {
    let key = limit_key(client_of(&request));
    let Some(slot) = state.limits.take_stream(key) else {
        tracing::info!(client = %state.limits.tags.of(key), "too many downloads at once");
        return too_many(ErrorCode::TooManyDownloads, STREAMS_RETRY_AFTER_SECS);
    };
    let response = next.run(request).await;
    if !response.status().is_success() {
        return response; // error answers are short: the slot is freed right away
    }
    // The slot travels inside the body: it is dropped (= freed) when the body
    // is finished or the client goes away — same pattern as M6.
    let (parts, body) = response.into_parts();
    let stream = futures_util::stream::unfold(
        (body.into_data_stream(), slot),
        |(mut data, slot)| async move { data.next().await.map(|chunk| (chunk, (data, slot))) },
    );
    // `parts` keeps every header, including the Content-Length set by /dl.
    Response::from_parts(parts, Body::from_stream(stream))
}

/// A 429 answer with `Retry-After`.
fn too_many(code: ErrorCode, retry_after: u64) -> Response {
    let mut response = AppError::new(code).into_response();
    if let Ok(value) = HeaderValue::from_str(&retry_after.to_string()) {
        response.headers_mut().insert(header::RETRY_AFTER, value);
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    fn xff(values: &[&str]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for v in values {
            headers.append("x-forwarded-for", HeaderValue::from_str(v).unwrap());
        }
        headers
    }

    #[test]
    fn client_ip_rules() {
        let trusted = [ip("127.0.0.1"), ip("10.0.0.2")];
        let cases = [
            // (peer, X-Forwarded-For headers, expected client)
            ("1.2.3.4", vec![], "1.2.3.4"),
            ("1.2.3.4", vec!["9.9.9.9"], "1.2.3.4"), // untrusted peer: header ignored
            ("127.0.0.1", vec!["9.9.9.9"], "9.9.9.9"),
            ("127.0.0.1", vec!["6.6.6.6, 9.9.9.9"], "9.9.9.9"), // spoofed left part ignored
            ("127.0.0.1", vec!["6.6.6.6", "9.9.9.9"], "9.9.9.9"), // two header lines
            ("127.0.0.1", vec!["9.9.9.9, 10.0.0.2"], "9.9.9.9"), // skip trusted hops
            ("127.0.0.1", vec!["not-an-ip, 9.9.9.9"], "9.9.9.9"),
            ("127.0.0.1", vec!["9.9.9.9, not-an-ip"], "127.0.0.1"), // garbage: use the peer
            ("127.0.0.1", vec!["10.0.0.2"], "10.0.0.2"),            // only trusted hops
            ("127.0.0.1", vec![], "127.0.0.1"),
            ("::ffff:127.0.0.1", vec!["9.9.9.9"], "9.9.9.9"), // IPv4-mapped = trusted
            ("::ffff:1.2.3.4", vec![], "1.2.3.4"),
            ("127.0.0.1", vec!["2001:db8::1"], "2001:db8::1"),
        ];
        for (peer, headers, expected) in cases {
            assert_eq!(
                client_ip(ip(peer), &xff(&headers), &trusted),
                ip(expected),
                "peer {peer}, XFF {headers:?}"
            );
        }
    }

    #[test]
    fn ipv6_is_limited_per_64() {
        assert_eq!(limit_key(ip("2001:db8:1:2:aaaa::1")), ip("2001:db8:1:2::"));
        assert_eq!(
            limit_key(ip("2001:db8:1:2::1")),
            limit_key(ip("2001:db8:1:2:ffff::9"))
        );
        assert_ne!(
            limit_key(ip("2001:db8:1:2::1")),
            limit_key(ip("2001:db8:1:3::1"))
        );
        assert_eq!(limit_key(ip("1.2.3.4")), ip("1.2.3.4"));
        assert_eq!(limit_key(ip("::ffff:1.2.3.4")), ip("1.2.3.4"));
    }

    #[test]
    fn log_tags_hide_the_address() {
        let tags = LogTag::new(false);
        let a = tags.of(ip("203.0.113.7"));
        assert_eq!(a.len(), 12);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert!(!a.contains("203"));
        assert_eq!(a, tags.of(ip("203.0.113.7")), "stable within a run");
        assert_eq!(a, tags.of(ip("::ffff:203.0.113.7")), "same client");
        assert_ne!(a, tags.of(ip("203.0.113.8")));
        assert_ne!(
            a,
            LogTag::new(false).of(ip("203.0.113.7")),
            "new key, new tag"
        );
        assert_eq!(LogTag::new(true).of(ip("203.0.113.7")), "203.0.113.7");
    }

    #[test]
    fn stream_slots_are_given_back() {
        let limits = RequestLimits::new(&Config {
            max_streams_per_ip: 2,
            ..Config::default()
        });
        let key = ip("1.2.3.4");
        let a = limits.take_stream(key).unwrap();
        let _b = limits.take_stream(key).unwrap();
        assert!(limits.take_stream(key).is_none(), "3rd slot");
        assert!(
            limits.take_stream(ip("5.6.7.8")).is_some(),
            "another client"
        );
        drop(a);
        assert!(limits.take_stream(key).is_some(), "slot freed");
    }

    #[test]
    fn resolve_rate_limit() {
        let limits = RequestLimits::new(&Config {
            rate_limit_resolve_per_min: 6,
            rate_limit_resolve_burst: 2,
            ..Config::default()
        });
        let key = ip("1.2.3.4");
        assert!(limits.check_resolve(key).is_ok());
        assert!(limits.check_resolve(key).is_ok());
        let retry_after = limits.check_resolve(key).unwrap_err();
        assert!((1..=10).contains(&retry_after), "{retry_after}"); // 6/min = one per 10 s
        assert!(limits.check_resolve(ip("5.6.7.8")).is_ok());
    }
}
