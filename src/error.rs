//! One error type for the whole app, turned into a JSON response automatically.
//!
//! Response shape (system-design §14):
//! `{ "error": { "code": "NOT_FOUND", "message": "..." } }`

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Serialize;

/// Stable error codes the frontend can rely on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    InvalidUrl,
    /// A pasted message contained no Instagram / Facebook / TikTok link.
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
    /// Too many HD (ffmpeg) downloads running right now.
    Busy,
    InvalidToken,
    TokenExpired,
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
            Self::TooLarge => StatusCode::PAYLOAD_TOO_LARGE,
            Self::RateLimited | Self::TooManyDownloads => StatusCode::TOO_MANY_REQUESTS,
            Self::Internal => StatusCode::INTERNAL_SERVER_ERROR,
            Self::UpstreamBlocked | Self::Busy => StatusCode::SERVICE_UNAVAILABLE,
            Self::Timeout => StatusCode::GATEWAY_TIMEOUT,
        }
    }

    /// Message shown to the user (Vietnamese; English locales come in Phase 5).
    pub fn user_message(self) -> &'static str {
        match self {
            Self::InvalidUrl => "Link không hợp lệ.",
            Self::NoLinkFound => {
                "Không tìm thấy link Instagram, Facebook hoặc TikTok trong nội dung đã dán."
            }
            Self::UnsupportedPlatform => "Hiện chỉ hỗ trợ Instagram, Facebook và TikTok.",
            Self::PrivateOrLoginRequired => "Nội dung riêng tư hoặc cần đăng nhập, không thể tải.",
            Self::NotFound => "Không tìm thấy nội dung. Bài viết có thể đã bị xoá.",
            Self::RateLimited => "Bạn thao tác quá nhanh, vui lòng thử lại sau ít phút.",
            Self::TooManyDownloads => {
                "Bạn đang tải nhiều file cùng lúc, hãy chờ các file trước tải xong."
            }
            Self::UpstreamBlocked => "Nền tảng đang tạm chặn, vui lòng thử lại sau.",
            Self::Timeout => "Xử lý quá lâu, vui lòng thử lại.",
            Self::TooLarge => "File quá lớn để tải.",
            Self::Busy => "Máy chủ đang bận, vui lòng thử lại sau ít phút.",
            Self::InvalidToken => "Link tải không hợp lệ.",
            Self::TokenExpired => "Link tải đã hết hạn, vui lòng phân tích lại.",
            Self::Internal => "Có lỗi xảy ra, vui lòng thử lại.",
        }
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
        if status.is_server_error() {
            tracing::error!(code = ?self.code, detail = ?self.detail, "request failed");
        } else {
            tracing::debug!(code = ?self.code, detail = ?self.detail, "request rejected");
        }
        let body = ErrorBody {
            error: ErrorPayload {
                code: self.code,
                message: self.code.user_message(),
            },
        };
        let mut response = (status, Json(body)).into_response();
        // Lets a middleware see *which* error this was without parsing the
        // JSON again (`pages::html_errors_for_browsers`). Never sent.
        response.extensions_mut().insert(self.code);
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
