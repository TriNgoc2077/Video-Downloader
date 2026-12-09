//! One error type for the whole app, turned into a JSON response automatically.
//!
//! Response shape (system-design §14):
//! `{ "error": { "code": "NOT_FOUND", "message": "..." } }`

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Serialize;

use crate::i18n::{Lang, Tr};

/// Stable error codes the frontend can rely on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    InvalidUrl,
    /// A pasted message contained no Instagram / Facebook / TikTok / YouTube / X link.
    NoLinkFound,
    UnsupportedPlatform,
    PrivateOrLoginRequired,
    NotFound,
    RateLimited,
    /// Too many downloads running at once from one client.
    TooManyDownloads,
    UpstreamBlocked,
    Timeout,
    TooLarge,
    /// Longer than the duration limit (YouTube: 3 minutes).
    TooLong,
    /// Too many HD (ffmpeg) downloads running right now.
    Busy,
    InvalidToken,
    TokenExpired,
    /// The post is on the takedown list (a valid copyright request).
    ContentRemoved,
    Internal,
}

impl ErrorCode {
    pub fn status(self) -> StatusCode {
        match self {
            Self::InvalidUrl
            | Self::NoLinkFound
            | Self::UnsupportedPlatform
            | Self::InvalidToken => StatusCode::BAD_REQUEST,
            Self::PrivateOrLoginRequired => StatusCode::FORBIDDEN,
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::TokenExpired => StatusCode::GONE,
            Self::ContentRemoved => StatusCode::UNAVAILABLE_FOR_LEGAL_REASONS,
            Self::TooLarge => StatusCode::PAYLOAD_TOO_LARGE,
            Self::TooLong => StatusCode::UNPROCESSABLE_ENTITY,
            Self::RateLimited | Self::TooManyDownloads => StatusCode::TOO_MANY_REQUESTS,
            Self::Internal => StatusCode::INTERNAL_SERVER_ERROR,
            Self::UpstreamBlocked | Self::Busy => StatusCode::SERVICE_UNAVAILABLE,
            Self::Timeout => StatusCode::GATEWAY_TIMEOUT,
        }
    }

    /// Message shown to the user, in `lang`.
    pub fn user_message(self, lang: Lang) -> &'static str {
        self.message().get(lang)
    }

    fn message(self) -> Tr {
        let (vi, en) = match self {
            Self::InvalidUrl => ("Link không hợp lệ.", "This link is not valid."),
            Self::NoLinkFound => (
                "Không tìm thấy link Instagram, Facebook, TikTok, YouTube hoặc X trong nội dung đã dán.",
                "No Instagram, Facebook, TikTok, YouTube or X link in what you pasted.",
            ),
            Self::UnsupportedPlatform => (
                "Hiện chỉ hỗ trợ Instagram, Facebook, TikTok, X và video ngắn YouTube.",
                "Only Instagram, Facebook, TikTok, X and short YouTube videos are supported.",
            ),
            Self::PrivateOrLoginRequired => (
                "Không tải được bài viết này.",
                "This post cannot be downloaded.",
            ),
            Self::NotFound => (
                "Không tìm thấy nội dung. Bài viết có thể đã bị xoá.",
                "Nothing found. The post may have been deleted.",
            ),
            Self::RateLimited => (
                "Bạn thao tác quá nhanh, vui lòng thử lại sau ít phút.",
                "Too many tries in a short time. Please try again in a few minutes.",
            ),
            Self::TooManyDownloads => (
                "Bạn đang tải nhiều file cùng lúc, hãy chờ các file trước tải xong.",
                "Too many downloads at once. Wait for the earlier ones to finish.",
            ),
            Self::UpstreamBlocked => (
                "Nền tảng đang tạm chặn, vui lòng thử lại sau.",
                "The platform is blocking us for now. Please try again later.",
            ),
            Self::Timeout => (
                "Xử lý quá lâu, vui lòng thử lại.",
                "This took too long. Please try again.",
            ),
            Self::TooLarge => ("File quá lớn để tải.", "The file is too large to download."),
            Self::TooLong => (
                "Video quá dài để tải.",
                "The video is too long to download.",
            ),
            Self::Busy => (
                "Máy chủ đang bận, vui lòng thử lại sau ít phút.",
                "The server is busy. Please try again in a few minutes.",
            ),
            Self::InvalidToken => ("Link tải không hợp lệ.", "This download link is not valid."),
            Self::TokenExpired => (
                "Link tải đã hết hạn, vui lòng phân tích lại.",
                "This download link has expired. Please paste the post link again.",
            ),
            Self::ContentRemoved => (
                "Bài này đã được gỡ khỏi PasteGo theo yêu cầu của chủ sở hữu.",
                "This post was removed from PasteGo at the owner's request.",
            ),
            Self::Internal => (
                "Có lỗi xảy ra, vui lòng thử lại.",
                "Something went wrong. Please try again.",
            ),
        };
        Tr { vi, en }
    }
}

/// An error that can be returned from any handler.
///
/// `detail` is for logs only — it is never sent to the user (it may contain
/// internal information such as tool output).
#[derive(Debug, Clone, thiserror::Error)]
#[error("{code:?}")]
pub struct AppError {
    pub code: ErrorCode,
    pub detail: Option<String>,
}

impl AppError {
    pub fn new(code: ErrorCode) -> Self {
        Self { code, detail: None }
    }

    pub fn with_detail(code: ErrorCode, detail: impl Into<String>) -> Self {
        Self {
            code,
            detail: Some(detail.into()),
        }
    }
}

/// Lets `?` convert an `ErrorCode` straight into an `AppError`.
impl From<ErrorCode> for AppError {
    fn from(code: ErrorCode) -> Self {
        Self::new(code)
    }
}

#[derive(Serialize)]
struct ErrorBody {
    error: ErrorPayload,
}

#[derive(Serialize)]
struct ErrorPayload {
    code: ErrorCode,
    message: &'static str,
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let status = self.code.status();
        // `detail` often is a tool's error output, which can quote the link
        // or the post id: neither may reach the logs (privacy page).
        let detail = self.detail.as_deref().map(log_safe);
        if status.is_server_error() {
            tracing::error!(code = ?self.code, detail = ?detail, "request failed");
        } else {
            tracing::debug!(code = ?self.code, detail = ?detail, "request rejected");
        }
        // Vietnamese here; `i18n::localize_errors` swaps in English.
        let body = ErrorBody {
            error: ErrorPayload {
                code: self.code,
                message: self.code.user_message(Lang::Vi),
            },
        };
        let mut response = (status, Json(body)).into_response();
        // Lets a middleware see *which* error this was without parsing the
        // JSON again (`pages::html_errors_for_browsers`). Never sent.
        response.extensions_mut().insert(self.code);
        response
    }
}

/// The JSON error body for `code` in `lang` (what [`AppError`] sends).
pub fn json_body(code: ErrorCode, lang: Lang) -> String {
    let body = ErrorBody {
        error: ErrorPayload {
            code,
            message: code.user_message(lang),
        },
    };
    serde_json::to_string(&body).expect("plain strings serialize")
}

/// Text that is safe to log: every `http(s)://…` becomes `<url host>`, and
/// the id yt-dlp / gallery-dl print after their extractor name
/// (`[TikTok] 7301234567890: …`) becomes `<id>`.
pub fn log_safe(text: &str) -> String {
    crate::stream::redact_urls(text)
        .lines()
        .map(redact_tool_id)
        .collect::<Vec<_>>()
        .join("\n")
}

/// `ERROR: [instagram] DAbC123xyz: Requested content…` → `ERROR: [instagram] <id>: Requested content…`
fn redact_tool_id(line: &str) -> String {
    let Some(open) = line.find('[') else {
        return line.to_owned();
    };
    let Some(close) = line[open..].find("] ").map(|i| open + i) else {
        return line.to_owned();
    };
    // gallery-dl writes its log level in brackets (`[error] HttpError: …`):
    // what follows is the error's name, not an id.
    if matches!(
        &line[open + 1..close],
        "error" | "warning" | "info" | "debug"
    ) {
        return line.to_owned();
    }
    let after = &line[close + 2..];
    match after.split_once(':') {
        // An id: one word, no spaces, not our own `<url …>` marker.
        Some((id, rest))
            if !id.is_empty() && !id.contains(char::is_whitespace) && !id.starts_with('<') =>
        {
            format!("{}] <id>:{rest}", &line[..close])
        }
        _ => line.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_safe_hides_links_and_post_ids() {
        let stderr = "WARNING: [TikTok] 7301234567890: Falling back\n\
                      ERROR: [instagram] DAbC123xyz: Requested content is not available\n\
                      ERROR: Unsupported URL: https://www.tiktok.com/@meo/video/7301234567890?x=1\n\
                      [error] HttpError: '401 Unauthorized' for 'https://www.facebook.com/reel/123'";
        let safe = log_safe(stderr);
        for secret in ["7301234567890", "DAbC123xyz", "@meo", "/reel/123"] {
            assert!(!safe.contains(secret), "{secret} in {safe}");
        }
        assert!(safe.contains("[TikTok] <id>: Falling back"), "{safe}");
        assert!(
            safe.contains("Requested content is not available"),
            "{safe}"
        );
        assert!(safe.contains("<url www.tiktok.com>"), "{safe}");
        assert!(safe.contains("HttpError: '401 Unauthorized'"), "{safe}");
    }

    #[test]
    fn codes_serialize_in_screaming_snake_case() {
        let json = serde_json::to_string(&ErrorCode::PrivateOrLoginRequired).unwrap();
        assert_eq!(json, "\"PRIVATE_OR_LOGIN_REQUIRED\"");
    }

    #[test]
    fn status_mapping_matches_design_doc() {
        assert_eq!(ErrorCode::InvalidUrl.status(), StatusCode::BAD_REQUEST);
        assert_eq!(ErrorCode::TokenExpired.status(), StatusCode::GONE);
        assert_eq!(
            ErrorCode::RateLimited.status(),
            StatusCode::TOO_MANY_REQUESTS
        );
        assert_eq!(ErrorCode::Timeout.status(), StatusCode::GATEWAY_TIMEOUT);
    }
}
