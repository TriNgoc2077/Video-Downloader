//! `GET /dl/{token}` — the actual download (system-design §6).

use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::response::Response;

use crate::AppState;
use crate::error::{AppError, ErrorCode};
use crate::model::Source;
use crate::stream::{direct, mux};
use crate::token::Job;

/// `GET /dl/{token}`. The token is never logged: it holds CDN URLs and cookies.
pub async fn download(
    State(state): State<AppState>,
    Path(token): Path<String>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    let Job::File {
        source, filename, ..
    } = state.tokens.open(&token)?
    else {
        return Err(AppError::with_detail(
            ErrorCode::InvalidToken,
            "a ZIP token was sent to /dl",
        ));
    };
    match &source {
        Source::Direct(remote) => direct::send(&state.streamer, remote, &filename, &headers).await,
        Source::Muxed { video, audio } => mux::send(&state.streamer, video, audio, &filename).await,
    }
}
