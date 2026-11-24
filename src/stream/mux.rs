//! HD video: join a picture-only file and a sound-only file with ffmpeg while
//! streaming (system-design §9.7). `-c copy` = no re-encoding, so it is fast
//! and light (Phase 0: 0,4 s, ~66 MB RAM for a 13 s reel).
//!
//! ```text
//! CDN video ─┐
//!            ├─► ffmpeg -c copy … -f mp4 pipe:1 ─► stdout ─► client
//! CDN audio ─┘
//! ```
//!
//! No `Content-Length` and no resuming: the file is made on the fly.

use std::process::Stdio;

use axum::body::Body;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::Response;
use bytes::Bytes;
use tokio::io::AsyncReadExt;
use tokio::process::{Child, ChildStdout, Command};
use tokio::sync::OwnedSemaphorePermit;
use tokio::task::JoinHandle;
use tokio::time::timeout;

use super::{Streamer, abort, add_download_headers, redact_urls, safe_header_value};
use crate::error::{AppError, ErrorCode};
use crate::extractor::process::read_tail;
use crate::model::Remote;

const CHUNK: usize = 64 * 1024;
const MAX_STDERR: usize = 16 * 1024;

/// Join `video` + `audio` and stream the result as `filename`.
pub async fn send(
    streamer: &Streamer,
    video: &Remote,
    audio: &Remote,
    filename: &str,
) -> Result<Response, AppError> {
    streamer.check(&video.url)?;
    streamer.check(&audio.url)?;

    // 1. A free ffmpeg slot, or "busy" after a short wait.
    let slot = timeout(
        streamer.mux_queue_timeout,
        streamer.mux_slots.clone().acquire_owned(),
    )
    .await
    .map_err(|_| AppError::with_detail(ErrorCode::Busy, "all ffmpeg slots in use"))?
    .expect("semaphore is never closed");

    // 2. Start ffmpeg. `kill_on_drop`: whenever `child` is dropped — client
    //    gone, error, timeout — the process is killed.
    let mut child = Command::new(&streamer.ffmpeg)
        .args(command_args(
            video,
            audio,
            streamer.policy.allows_http(),
            streamer.mux_io_timeout,
        ))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| {
            AppError::with_detail(ErrorCode::Internal, format!("cannot start ffmpeg: {e}"))
        })?;
    let mut stdout = child.stdout.take().expect("stdout is piped");
    let stderr = child.stderr.take().expect("stderr is piped");
    // Read stderr in the background, or ffmpeg blocks once that pipe is full.
    let stderr = tokio::spawn(read_tail(stderr, MAX_STDERR));

    // 3. Wait for the first bytes *before* answering: if the CDN refuses,
    //    the client still gets a proper error instead of an empty "200".
    let mut first = vec![0u8; CHUNK];
    let n = timeout(streamer.mux_first_byte_timeout, stdout.read(&mut first))
        .await
        .map_err(|_| AppError::with_detail(ErrorCode::Timeout, "ffmpeg produced nothing"))?
        .map_err(|e| AppError::with_detail(ErrorCode::Internal, format!("ffmpeg stdout: {e}")))?;
    if n == 0 {
        let _ = child.wait().await;
        return Err(ffmpeg_error(stderr).await);
    }
    first.truncate(n);
    tracing::info!(
        host = video.url.host_str().unwrap_or("?"),
        "muxed download started"
    );

    // 4. Stream the rest.
    let state = MuxState {
        stdout,
        child,
        stderr: Some(stderr),
        _slot: slot,
        first: Some(Bytes::from(first)),
        sent: 0,
        max_bytes: streamer.max_bytes,
        finished: false,
    };
    let mut response = Response::new(Body::from_stream(futures_util::stream::unfold(
        state, next_chunk,
    )));
    *response.status_mut() = StatusCode::OK;
    response
        .headers_mut()
        .insert(header::ACCEPT_RANGES, HeaderValue::from_static("none"));
    add_download_headers(&mut response, filename);
    Ok(response)
}

/// Everything a running mux needs. It lives inside the response body: when
/// the body is dropped (download finished or client gone), `child` is dropped
/// → ffmpeg is killed, and `_slot` is dropped → the ffmpeg slot is freed.
struct MuxState {
    stdout: ChildStdout,
    child: Child,
    stderr: Option<JoinHandle<Result<Vec<u8>, crate::extractor::process::ProcessError>>>,
    _slot: OwnedSemaphorePermit,
    first: Option<Bytes>,
    sent: u64,
    max_bytes: u64,
    finished: bool,
}

/// Produce the next piece of the body, or `None` at a clean end.
async fn next_chunk(mut state: MuxState) -> Option<(Result<Bytes, std::io::Error>, MuxState)> {
    if state.finished {
        return None;
    }
    let chunk = match state.first.take() {
        Some(first) => first,
        None => {
            let mut buf = vec![0u8; CHUNK];
            match state.stdout.read(&mut buf).await {
                Ok(0) => {
                    // stdout closed: did ffmpeg succeed? If not, the file is
                    // incomplete → end with an error so the phone does not keep it.
                    state.finished = true;
                    return match state.child.wait().await {
                        Ok(status) if status.success() => None,
                        _ => {
                            let detail = match state.stderr.take() {
                                Some(task) => stderr_text(task).await,
                                None => String::new(),
                            };
                            tracing::warn!(stderr = %detail, "ffmpeg failed midway");
                            Some((Err(abort("ffmpeg failed")), state))
                        }
                    };
                }
                Ok(n) => {
                    buf.truncate(n);
                    Bytes::from(buf)
                }
                Err(e) => {
                    state.finished = true;
                    return Some((Err(e), state));
                }
            }
        }
    };
    state.sent += chunk.len() as u64;
    if state.sent > state.max_bytes {
        state.finished = true;
        return Some((Err(abort("file larger than the limit")), state));
    }
    Some((Ok(chunk), state))
}

/// The ffmpeg command line.
fn command_args(
    video: &Remote,
    audio: &Remote,
    allow_http: bool,
    io_timeout: std::time::Duration,
) -> Vec<String> {
    // Only network protocols: ffmpeg can also read local files, playlists…
    let protocols = if allow_http {
        "http,https,tls,tcp"
    } else {
        "https,tls,tcp"
    };
    let mut list: Vec<String> = ["-nostdin", "-hide_banner", "-loglevel", "error"]
        .map(String::from)
        .to_vec();
    for input in [video, audio] {
        // Input options apply to the next `-i` only, so repeat them per input.
        list.extend(["-protocol_whitelist".into(), protocols.into()]);
        // Give up when the CDN sends nothing for this long (microseconds).
        list.extend(["-rw_timeout".into(), io_timeout.as_micros().to_string()]);
        let mut extra = String::new();
        for (name, value) in input.headers.iter().filter(|(_, v)| safe_header_value(v)) {
            if name.eq_ignore_ascii_case("user-agent") {
                list.extend(["-user_agent".into(), value.clone()]);
            } else {
                extra.push_str(&format!("{name}: {value}\r\n"));
            }
        }
        if !extra.is_empty() {
            list.extend(["-headers".into(), extra]);
        }
        list.extend(["-i".into(), input.url.to_string()]);
    }
    list.extend(
        [
            "-map",
            "0:v:0", // picture from the 1st input
            "-map",
            "1:a:0", // sound from the 2nd
            "-c",
            "copy", // no re-encoding
            // Exit with an error code when an input breaks. Without it, ffmpeg
            // treats a CDN connection cut midway as a normal end (exit 0) and
            // the phone would keep half a video as a finished download.
            "-xerror",
            // A "fragmented" mp4 can be written front to back into a pipe.
            "-movflags",
            "frag_keyframe+empty_moov",
            "-f",
            "mp4",
            "pipe:1",
        ]
        .map(String::from),
    );
    list
}

async fn stderr_text(
    task: JoinHandle<Result<Vec<u8>, crate::extractor::process::ProcessError>>,
) -> String {
    match task.await {
        Ok(Ok(bytes)) => redact_urls(&String::from_utf8_lossy(&bytes)),
        _ => String::new(),
    }
}

/// ffmpeg stopped before producing anything: why?
async fn ffmpeg_error(
    stderr: JoinHandle<Result<Vec<u8>, crate::extractor::process::ProcessError>>,
) -> AppError {
    let text = stderr_text(stderr).await;
    let lower = text.to_lowercase();
    let code = if lower.contains("403 forbidden") || lower.contains("401 unauthorized") {
        ErrorCode::UpstreamBlocked
    } else if lower.contains("404 not found") || lower.contains("410 gone") {
        ErrorCode::NotFound
    } else if lower.contains("server returned") || lower.contains("connection") {
        ErrorCode::UpstreamBlocked
    } else {
        ErrorCode::Internal
    };
    AppError::with_detail(code, format!("ffmpeg: {}", text.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use url::Url;

    fn remote(url: &str, headers: &[(&str, &str)]) -> Remote {
        Remote {
            url: Url::parse(url).unwrap(),
            headers: headers
                .iter()
                .map(|(n, v)| (n.to_string(), v.to_string()))
                .collect(),
        }
    }

    #[test]
    fn command_line() {
        let video = remote(
            "https://v.fbcdn.net/v.mp4",
            &[
                ("User-Agent", "UA"),
                ("Referer", "https://www.tiktok.com/"),
                ("Cookie", "a=1"),
            ],
        );
        let audio = remote(
            "https://v.fbcdn.net/a.m4a",
            &[("Referer", "bad\r\nInjected: 1")],
        );
        let args = command_args(&video, &audio, false, std::time::Duration::from_secs(30));
        let joined = args.join(" ");
        assert!(joined.starts_with(
            "-nostdin -hide_banner -loglevel error -protocol_whitelist https,tls,tcp"
        ));
        assert!(joined.contains("-user_agent UA -headers Referer: https://www.tiktok.com/\r\nCookie: a=1\r\n -i https://v.fbcdn.net/v.mp4"));
        assert!(
            !joined.contains("Injected"),
            "header with a line break must be dropped"
        );
        assert_eq!(
            args.iter().filter(|a| *a == "-protocol_whitelist").count(),
            2
        );
        assert!(
            joined.ends_with("-c copy -xerror -movflags frag_keyframe+empty_moov -f mp4 pipe:1")
        );
    }
}
