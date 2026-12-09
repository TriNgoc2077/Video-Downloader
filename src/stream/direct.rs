//! One CDN file → client, as a stream, with `Range` (resume) support.
//!
//! ```text
//! phone ──GET /dl/<token>, Range: bytes=1000000-──► server ──GET <cdn url>, Range, Referer, Cookie──► CDN
//! phone ◄──206 + Content-Range + chunks────────────  server ◄──206 + chunks─────────────────────────  CDN
//! ```
//!
//! Only chosen headers cross the server, in both directions: the CDN never
//! sees the phone's headers, the phone never sees the CDN's cookies.

use axum::body::Body;
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use bytes::Bytes;
use futures_util::{Stream, StreamExt, TryStreamExt};

use super::{Streamer, abort, add_download_headers, safe_header_value};
use crate::error::{AppError, ErrorCode};
use crate::model::Remote;

/// CDN response headers passed on to the phone (everything else is dropped:
/// `Set-Cookie`, CORS, `Content-Encoding`, …).
const FORWARDED: &[HeaderName] = &[
    header::CONTENT_LENGTH,
    header::CONTENT_RANGE,
    header::ACCEPT_RANGES,
    header::ETAG,
    header::LAST_MODIFIED,
];

/// Stream `remote` to the client as `filename`.
pub async fn send(
    streamer: &Streamer,
    remote: &Remote,
    filename: &str,
    client_headers: &HeaderMap,
) -> Result<Response, AppError> {
    streamer.check(&remote.url)?;

    let mut request = cdn_request(streamer, remote);
    if let Some(range) = client_headers.get(header::RANGE).filter(|v| valid_range(v)) {
        request = request.header(header::RANGE, range.clone());
    }
    if let Some(if_range) = client_headers
        .get(header::IF_RANGE)
        .filter(|v| v.len() <= 200)
    {
        request = request.header(header::IF_RANGE, if_range.clone());
    }

    let upstream = request.send().await.map_err(upstream_error)?;
    let status = upstream.status();
    let host = remote.url.host_str().unwrap_or("?");
    tracing::info!(host, status = status.as_u16(), "direct download");

    match status {
        StatusCode::OK | StatusCode::PARTIAL_CONTENT => {}
        // The requested range is past the end: tell the client, like the CDN did.
        StatusCode::RANGE_NOT_SATISFIABLE => {
            let mut response = StatusCode::RANGE_NOT_SATISFIABLE.into_response();
            copy_headers(
                upstream.headers(),
                response.headers_mut(),
                &[header::CONTENT_RANGE],
            );
            return Ok(response);
        }
        other => return Err(status_error(other)),
    }

    // Refuse before sending anything when the size is known to be too big.
    // For a 206 the *total* size counts, or the limit could be dodged by
    // downloading in small pieces.
    let total = total_size(upstream.headers(), status);
    if let Some(total) = total
        && total > streamer.max_bytes
    {
        return Err(AppError::with_detail(
            ErrorCode::TooLarge,
            format!("{total} bytes > {}", streamer.max_bytes),
        ));
    }

    let mut response = Response::new(Body::empty());
    *response.status_mut() = status;
    copy_headers(upstream.headers(), response.headers_mut(), FORWARDED);
    if !response.headers().contains_key(header::ACCEPT_RANGES) {
        response
            .headers_mut()
            .insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    }
    add_download_headers(&mut response, filename);

    let chunks = upstream
        .bytes_stream()
        .map_err(|e| abort(&e.without_url().to_string()));
    *response.body_mut() = Body::from_stream(capped(chunks, streamer.max_bytes));
    Ok(response)
}

/// Pass the chunks through, but end with an error (= broken download) once
/// more than `max` bytes went by. Needed when the size is not known upfront.
pub(crate) fn capped<S>(chunks: S, max: u64) -> impl Stream<Item = Result<Bytes, std::io::Error>>
where
    S: Stream<Item = Result<Bytes, std::io::Error>> + Send + 'static,
{
    let chunks = Box::pin(chunks);
    // State carried from one chunk to the next: (stream, bytes sent so far, finished?)
    futures_util::stream::unfold(
        (chunks, 0u64, false),
        move |(mut chunks, sent, finished)| async move {
            if finished {
                return None;
            }
            match chunks.next().await {
                None => None,
                Some(Ok(chunk)) => {
                    let sent = sent + chunk.len() as u64;
                    if sent > max {
                        Some((
                            Err(abort("file larger than the limit")),
                            (chunks, sent, true),
                        ))
                    } else {
                        Some((Ok(chunk), (chunks, sent, false)))
                    }
                }
                Some(Err(e)) => Some((Err(e), (chunks, sent, true))),
            }
        },
    )
}

/// A GET to the CDN carrying only the headers from the token.
pub(super) fn cdn_request(streamer: &Streamer, remote: &Remote) -> reqwest::RequestBuilder {
    cdn_get(&streamer.http, remote)
}

/// [`cdn_request`] with a client of its own, for a background task.
pub(super) fn cdn_get(http: &reqwest::Client, remote: &Remote) -> reqwest::RequestBuilder {
    let mut request = http.get(remote.url.clone());
    for (name, value) in &remote.headers {
        if safe_header_value(value) {
            request = request.header(name.as_str(), value.as_str());
        }
    }
    request
}

/// Our error code for a CDN answer that is not a success.
pub(super) fn status_error(status: StatusCode) -> AppError {
    let code = match status {
        StatusCode::FORBIDDEN | StatusCode::UNAUTHORIZED | StatusCode::TOO_MANY_REQUESTS => {
            ErrorCode::UpstreamBlocked
        }
        s if s.is_client_error() => ErrorCode::NotFound,
        _ => ErrorCode::UpstreamBlocked,
    };
    AppError::with_detail(code, format!("CDN answered {status}"))
}

/// Accept only one plain byte range, e.g. `bytes=1000-` or `bytes=0-499`.
fn valid_range(value: &HeaderValue) -> bool {
    let Ok(text) = value.to_str() else {
        return false;
    };
    let Some(spec) = text.strip_prefix("bytes=") else {
        return false;
    };
    text.len() <= 64
        && !spec.is_empty()
        && spec.chars().all(|c| c.is_ascii_digit() || c == '-')
        && spec.matches('-').count() == 1
}

/// Full file size: `Content-Range: bytes 0-99/12345` (206) or `Content-Length` (200).
fn total_size(headers: &HeaderMap, status: StatusCode) -> Option<u64> {
    let text = |name| {
        headers
            .get(name)
            .and_then(|v: &HeaderValue| v.to_str().ok())
    };
    if status == StatusCode::PARTIAL_CONTENT {
        text(header::CONTENT_RANGE)?
            .rsplit_once('/')?
            .1
            .parse()
            .ok()
    } else {
        text(header::CONTENT_LENGTH)?.parse().ok()
    }
}

fn copy_headers(from: &reqwest::header::HeaderMap, to: &mut HeaderMap, names: &[HeaderName]) {
    for name in names {
        if let Some(value) = from.get(name) {
            to.insert(name.clone(), value.clone());
        }
    }
}

/// Network errors. `without_url()`: reqwest's message would contain the full
/// signed CDN URL, which must not reach the logs.
pub(super) fn upstream_error(e: reqwest::Error) -> AppError {
    let code = if e.is_timeout() {
        ErrorCode::Timeout
    } else {
        ErrorCode::UpstreamBlocked
    };
    AppError::with_detail(code, format!("CDN request failed: {}", e.without_url()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_header_validation() {
        let ok = ["bytes=0-", "bytes=1000000-", "bytes=0-499", "bytes=-500"];
        let bad = [
            "bytes=",
            "bytes=0-1,5-9",
            "items=0-1",
            "bytes=a-b",
            "bytes=0--1",
        ];
        for v in ok {
            assert!(valid_range(&HeaderValue::from_static(v)), "{v}");
        }
        for v in bad {
            assert!(!valid_range(&HeaderValue::from_static(v)), "{v}");
        }
    }

    #[test]
    fn total_size_from_headers() {
        let mut headers = HeaderMap::new();
        headers.insert(header::CONTENT_LENGTH, HeaderValue::from_static("500"));
        headers.insert(
            header::CONTENT_RANGE,
            HeaderValue::from_static("bytes 0-499/9000"),
        );
        assert_eq!(total_size(&headers, StatusCode::OK), Some(500));
        assert_eq!(
            total_size(&headers, StatusCode::PARTIAL_CONTENT),
            Some(9000)
        );
        headers.insert(
            header::CONTENT_RANGE,
            HeaderValue::from_static("bytes 0-499/*"),
        );
        assert_eq!(total_size(&headers, StatusCode::PARTIAL_CONTENT), None);
    }
}
