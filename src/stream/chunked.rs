//! Fetch one CDN file as a series of `Range` requests (M30).
//!
//! YouTube's CDN (`googlevideo.com`) sends a whole-file request at about
//! playback speed and resets it after a while: in M30's test a 35 MB Short
//! took 68 s, and 3 downloads out of 4 were cut. Asked for 10 MB at a time it
//! answers at full speed (33 MB in 1.2 s). yt-dlp does the same
//! (`http_chunk_size`). ffmpeg cannot, so for these files we fetch the video
//! ourselves and pipe it into ffmpeg's stdin ([`super::mux`]).

use futures_util::StreamExt;
use reqwest::StatusCode;
use reqwest::header::{CONTENT_RANGE, HeaderMap, RANGE};
use tokio::io::{AsyncWrite, AsyncWriteExt};
use url::{Host, Url};

use super::direct::{cdn_get, status_error, upstream_error};
use crate::error::{AppError, ErrorCode};
use crate::model::Remote;

/// Size of each `Range` request: yt-dlp's `http_chunk_size` for YouTube.
pub const CHUNK_BYTES: u64 = 10 * 1024 * 1024;

/// CDNs that must be read in chunks (suffix match, like `CDN_DOMAINS`).
const CHUNKED_DOMAINS: &[&str] = &["googlevideo.com"];

/// Does this CDN file have to be fetched in chunks?
pub fn needs_chunks(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(host)) => CHUNKED_DOMAINS
            .iter()
            .any(|d| host == *d || host.ends_with(&format!(".{d}"))),
        _ => false,
    }
}

/// Why copying stopped early.
#[derive(Debug)]
pub enum FeedError {
    /// The CDN refused or broke: this is the reason to show.
    Upstream(AppError),
    /// Whoever reads our output (ffmpeg) stopped first: its own error says why.
    SinkClosed,
}

/// Copy `remote` into `sink` with `Range` requests of `chunk` bytes, and
/// close `sink` at the end. Returns the number of bytes copied.
///
/// The end of the file is a chunk shorter than asked, the total size from
/// `Content-Range`, or a `416` (the size was an exact multiple of `chunk`).
/// A CDN that ignores `Range` and answers `200` is copied whole.
pub async fn copy_in_chunks(
    http: reqwest::Client,
    remote: Remote,
    chunk: u64,
    max_bytes: u64,
    mut sink: impl AsyncWrite + Unpin,
) -> Result<u64, FeedError> {
    let mut copied = 0u64;
    loop {
        let range = format!("bytes={copied}-{}", copied + chunk - 1);
        let response = cdn_get(&http, &remote)
            .header(RANGE, range)
            .send()
            .await
            .map_err(|e| FeedError::Upstream(upstream_error(e)))?;
        let whole_file = match response.status() {
            StatusCode::PARTIAL_CONTENT => false,
            StatusCode::OK if copied == 0 => true,
            StatusCode::RANGE_NOT_SATISFIABLE if copied > 0 => break,
            other => return Err(FeedError::Upstream(status_error(other))),
        };
        let total = content_range_total(response.headers());

        let mut got = 0u64;
        let mut body = response.bytes_stream();
        while let Some(piece) = body.next().await {
            let piece = piece.map_err(|e| FeedError::Upstream(upstream_error(e)))?;
            got += piece.len() as u64;
            if copied + got > max_bytes {
                return Err(FeedError::Upstream(AppError::with_detail(
                    ErrorCode::TooLarge,
                    format!("chunked file over {max_bytes} bytes"),
                )));
            }
            sink.write_all(&piece)
                .await
                .map_err(|_| FeedError::SinkClosed)?;
        }
        copied += got;
        if whole_file || got < chunk || total.is_some_and(|total| copied >= total) {
            break;
        }
    }
    // Closing ffmpeg's stdin = "end of the video file".
    sink.shutdown().await.map_err(|_| FeedError::SinkClosed)?;
    Ok(copied)
}

/// The total size in `Content-Range: bytes 0-99/12345`, when the CDN gives it.
fn content_range_total(headers: &HeaderMap) -> Option<u64> {
    headers
        .get(CONTENT_RANGE)?
        .to_str()
        .ok()?
        .rsplit_once('/')?
        .1
        .parse()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::header::HeaderValue;

    #[test]
    fn only_youtube_cdn_is_chunked() {
        let chunked = |url: &str| needs_chunks(&Url::parse(url).unwrap());
        assert!(chunked(
            "https://rr3---sn-8pxuuxa-i5ozr.googlevideo.com/videoplayback?id=1"
        ));
        assert!(!chunked("https://instagram.fsgn5-1.fna.fbcdn.net/x.mp4"));
        assert!(!chunked("https://googlevideo.com.evil.com/x.mp4"));
        assert!(!chunked("https://evilgooglevideo.com/x.mp4"));
    }

    #[test]
    fn total_from_content_range() {
        let headers = |value: &'static str| {
            let mut map = HeaderMap::new();
            map.insert(CONTENT_RANGE, HeaderValue::from_static(value));
            map
        };
        assert_eq!(
            content_range_total(&headers("bytes 0-99/12345")),
            Some(12345)
        );
        assert_eq!(content_range_total(&headers("bytes 0-99/*")), None);
        assert_eq!(content_range_total(&HeaderMap::new()), None);
    }
}
