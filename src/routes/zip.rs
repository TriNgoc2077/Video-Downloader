//! `GET /zip/{token}` — "download all" as one ZIP (system-design §5.3).

use axum::extract::{Path, State};
use axum::response::Response;

use crate::AppState;
use crate::error::{AppError, ErrorCode};
use crate::stream::zip;
use crate::token::Job;

/// `GET /zip/{token}`. The token is never logged: it holds CDN URLs.
pub async fn download_all(
    State(state): State<AppState>,
    Path(token): Path<String>,
) -> Result<Response, AppError> {
    let Job::Zip { filename, entries } = state.tokens.open(&token)? else {
        return Err(AppError::with_detail(
            ErrorCode::InvalidToken,
            "a file token was sent to /zip",
        ));
    };
    zip::send(&state.streamer, &entries, &filename).await
}
