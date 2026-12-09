//! Sending files to the browser without ever storing them (system-design §5.2).
//!
//! - [`direct`]: one CDN file → client, byte for byte, with `Range` support.
//! - [`mux`]: video + audio → ffmpeg (copy, no re-encoding) → client.
//!   YouTube's video is fed to ffmpeg in `Range` chunks ([`chunked`]).
//! - [`zip`]: every file of a post → one ZIP, built on the fly.
//!
//! Both stream: memory use stays small whatever the file size, and nothing is
//! written to disk. Both **abort the connection** when something fails midway,
//! so the phone marks the download as failed instead of saving half a video.

pub mod chunked;
pub mod direct;
pub mod mux;
pub mod zip;

use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axum::http::{HeaderValue, header};
use axum::response::Response;
use reqwest::redirect::Policy;
use tokio::sync::Semaphore;
use url::{Host, Url};

use crate::config::Config;
use crate::error::{AppError, ErrorCode};
use crate::filename::content_disposition;

/// Domains our CDN downloads may come from (suffix match: `x.fbcdn.net` is
/// allowed by `fbcdn.net`). Extractors only ever return such URLs; this is a
/// second safety net so a download token can never point anywhere else.
pub const CDN_DOMAINS: &[&str] = &[
    "fbcdn.net",        // Instagram + Facebook
    "cdninstagram.com", // Instagram (older URLs)
    "tiktokcdn.com",
    "tiktokcdn-us.com",
    "tiktok.com", // v16-webapp-prime.tiktok.com …
    "tiktokv.com",
    "ibyteimg.com",
    "googlevideo.com", // YouTube video + sound (rr1---sn-….googlevideo.com)
    "ytimg.com",       // YouTube thumbnails (i.ytimg.com)
    "twimg.com",       // X: video.twimg.com (videos), pbs.twimg.com (photos, thumbnails)
];

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// No total time limit (a big file on a slow phone takes minutes), but the
/// CDN must send *something* this often.
const READ_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_CDN_REDIRECTS: usize = 3;

/// Which download URLs are allowed.
#[derive(Debug, Clone)]
pub struct CdnPolicy {
    loopback_for_tests: bool,
}

impl CdnPolicy {
    /// The real rules: https, no port, a domain in [`CDN_DOMAINS`].
    pub fn production() -> Self {
        Self {
            loopback_for_tests: false,
        }
    }

    /// For tests only: `http(s)://127.0.0.1:<any port>` (a wiremock server)
    /// and nothing else. Deliberately not reachable from `Config`/env.
    pub fn loopback_for_tests() -> Self {
        Self {
            loopback_for_tests: true,
        }
    }

    pub fn allows(&self, url: &Url) -> bool {
        if self.loopback_for_tests {
            return matches!(url.scheme(), "http" | "https")
                && url.host() == Some(Host::Ipv4([127, 0, 0, 1].into()));
        }
        if url.scheme() != "https" || url.port().is_some() {
            return false;
        }
        match url.host() {
            Some(Host::Domain(host)) => CDN_DOMAINS
                .iter()
                .any(|d| host == *d || host.ends_with(&format!(".{d}"))),
            _ => false,
        }
    }

    /// ffmpeg may read plain http only in tests.
    fn allows_http(&self) -> bool {
        self.loopback_for_tests
    }
}

/// Everything needed to stream downloads. One per server, shared.
pub struct Streamer {
    http: reqwest::Client,
    policy: CdnPolicy,
    ffmpeg: PathBuf,
    mux_slots: Arc<Semaphore>,
    max_bytes: u64,
    /// Limit for a whole "download all" ZIP.
    max_zip_bytes: u64,
    /// How long an HD download may wait for a free ffmpeg slot → else `BUSY`.
    pub mux_queue_timeout: Duration,
    /// How long ffmpeg may take to produce its first bytes.
    pub mux_first_byte_timeout: Duration,
    /// ffmpeg gives up when a CDN sends nothing for this long (like
    /// [`READ_TIMEOUT`] for direct downloads), so a stalled CDN cannot hold
    /// an ffmpeg slot forever.
    pub mux_io_timeout: Duration,
    /// Tests only: fetch *every* muxed video in chunks of this many bytes
    /// (the fake CDN is not `googlevideo.com`). `None` in production.
    pub chunk_bytes_for_tests: Option<u64>,
}

impl Streamer {
    pub fn new(config: &Config, policy: CdnPolicy) -> Result<Self, reqwest::Error> {
        let redirect_policy = policy.clone();
        let http = reqwest::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .read_timeout(READ_TIMEOUT)
            .user_agent(crate::platform::USER_AGENT)
            // A CDN may redirect, but only to another allowed CDN address.
            .redirect(Policy::custom(move |attempt| {
                if attempt.previous().len() >= MAX_CDN_REDIRECTS {
                    attempt.error("too many CDN redirects")
                } else if redirect_policy.allows(attempt.url()) {
                    attempt.follow()
                } else {
                    let host = attempt.url().host_str().unwrap_or("?").to_string();
                    attempt.error(format!("CDN redirect to {host} not allowed"))
                }
            }))
            .build()?;
        Ok(Self {
            http,
            policy,
            ffmpeg: config.ffmpeg_path.clone(),
            mux_slots: Arc::new(Semaphore::new(config.ffmpeg_max_concurrency.max(1))),
            max_bytes: config.max_filesize_mb * 1024 * 1024,
            max_zip_bytes: config.max_zip_mb * 1024 * 1024,
            mux_queue_timeout: Duration::from_secs(10),
            mux_first_byte_timeout: Duration::from_secs(30),
            mux_io_timeout: READ_TIMEOUT,
            chunk_bytes_for_tests: None,
        })
    }

    /// Size of the `Range` requests this file must be fetched in, or `None`
    /// for one ordinary request (see [`chunked`]).
    fn chunk_size(&self, url: &Url) -> Option<u64> {
        self.chunk_bytes_for_tests
            .or_else(|| chunked::needs_chunks(url).then_some(chunked::CHUNK_BYTES))
    }

    /// Refuse URLs outside the CDN allowlist. Logged loudly: it means an
    /// extractor returned an unexpected domain (maybe a new TikTok CDN).
    fn check(&self, url: &Url) -> Result<(), AppError> {
        if self.policy.allows(url) {
            return Ok(());
        }
        let host = url.host_str().unwrap_or("?");
        tracing::error!(host, "download URL outside the CDN allowlist");
        Err(AppError::with_detail(
            ErrorCode::Internal,
            format!("CDN host {host} not allowed"),
        ))
    }
}

/// `Content-Type` from our own file name (CDNs often say `application/octet-stream`).
pub fn content_type(filename: &str) -> &'static str {
    let ext = filename
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "mp4" => "video/mp4",
        "m4a" => "audio/mp4",
        "mp3" => "audio/mpeg",
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "heic" => "image/heic",
        "zip" => "application/zip",
        _ => "application/octet-stream",
    }
}

/// Headers every download response gets.
fn add_download_headers(response: &mut Response, filename: &str) {
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(content_type(filename)),
    );
    if let Ok(value) = HeaderValue::from_str(&content_disposition(filename)) {
        headers.insert(header::CONTENT_DISPOSITION, value);
    }
    // Every token is personal and short-lived: never cache.
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
}

/// No header value from a token may contain a line break (header injection).
fn safe_header_value(value: &str) -> bool {
    !value.contains(['\r', '\n'])
}

/// Replace every `http(s)://…` in `text` with just its host, so logs never
/// contain signed CDN URLs.
pub fn redact_urls(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("http") {
        let candidate = &rest[start..];
        if !(candidate.starts_with("http://") || candidate.starts_with("https://")) {
            out.push_str(&rest[..start + 4]);
            rest = &rest[start + 4..];
            continue;
        }
        out.push_str(&rest[..start]);
        let end = candidate
            .find(|c: char| c.is_whitespace() || matches!(c, '\'' | '"' | '<' | '>'))
            .unwrap_or(candidate.len());
        let host = Url::parse(&candidate[..end])
            .ok()
            .and_then(|u| u.host_str().map(str::to_string))
            .unwrap_or_else(|| "?".to_string());
        out.push_str(&format!("<url {host}>"));
        rest = &candidate[end..];
    }
    out.push_str(rest);
    out
}

/// An error that ends a response body midway (the client sees a broken download).
fn abort(reason: &str) -> io::Error {
    io::Error::other(reason.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cdn_allowlist() {
        let policy = CdnPolicy::production();
        let ok = [
            "https://instagram.fsgn5-1.fna.fbcdn.net/o1/v/x.mp4",
            "https://scontent.fsgn5-5.fna.fbcdn.net/v/x.jpg",
            "https://v16-webapp-prime.tiktok.com/video/tos/x",
            "https://p16-common-sign.tiktokcdn.com/x.jpeg",
            "https://rr3---sn-8pxuuxa-i5ozr.googlevideo.com/videoplayback?id=1",
            "https://i.ytimg.com/vi/iUhKSn4tEgk/maxresdefault.jpg",
            "https://video.twimg.com/ext_tw_video/1/pu/vid/avc1/720x1280/a.mp4",
            "https://pbs.twimg.com/media/AbCdEf?format=jpg&name=orig",
        ];
        let refused = [
            "http://video.fna.fbcdn.net/x.mp4",   // not https
            "https://video.fbcdn.net:8443/x.mp4", // explicit port
            "https://evilfbcdn.net/x.mp4",        // look-alike
            "https://fbcdn.net.evil.com/x.mp4",   // look-alike
            "https://127.0.0.1/x.mp4",            // IP
            "https://example.com/x.mp4",
            "https://googlevideo.com.evil.com/x.mp4", // look-alike
            "https://eviltwimg.com/x.mp4",            // look-alike
        ];
        for url in ok {
            assert!(policy.allows(&Url::parse(url).unwrap()), "{url}");
        }
        for url in refused {
            assert!(!policy.allows(&Url::parse(url).unwrap()), "{url}");
        }
        let test_policy = CdnPolicy::loopback_for_tests();
        assert!(test_policy.allows(&Url::parse("http://127.0.0.1:4321/x").unwrap()));
        assert!(!test_policy.allows(&Url::parse("http://10.0.0.1/x").unwrap()));
    }

    #[test]
    fn urls_are_redacted_from_logs() {
        let stderr = "[https @ 0x1] HTTP error 403 Forbidden\n\
                      https://v16.tiktok.com/video/x?sig=SECRET: Server returned 403 Forbidden";
        let redacted = redact_urls(stderr);
        assert!(!redacted.contains("SECRET"), "{redacted}");
        assert!(redacted.contains("<url v16.tiktok.com>"), "{redacted}");
        assert!(redacted.contains("[https @ 0x1]"), "{redacted}");
    }

    #[test]
    fn content_types() {
        assert_eq!(content_type("a - HD.mp4"), "video/mp4");
        assert_eq!(content_type("01.JPG"), "image/jpeg");
        assert_eq!(content_type("audio.mp3"), "audio/mpeg");
        assert_eq!(content_type("noext"), "application/octet-stream");
    }
}
