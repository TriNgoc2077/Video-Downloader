//! HTML pages (rendered on the server with askama) and `/static/…` files.

use askama::Template;
use axum::extract::{Path, Request};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{Html, IntoResponse, Response};

use crate::assets;
use crate::error::{AppError, ErrorCode};
use crate::security;

/// What every page needs from the server: the inlined CSS and the URLs of
/// the hashed files. Templates read it as `layout.…` (see `base.html`).
pub struct Layout {
    pub css: &'static str,
    pub app_js_url: &'static str,
    pub icon_url: &'static str,
}

impl Layout {
    pub fn new() -> Self {
        Self {
            css: assets::CSS,
            app_js_url: assets::url("app.js"),
            icon_url: assets::url("icon.svg"),
        }
    }
}

impl Default for Layout {
    fn default() -> Self {
        Self::new()
    }
}

/// `templates/home.html`
#[derive(Template)]
#[template(path = "home.html")]
pub struct HomePage {
    pub layout: Layout,
}

/// `templates/error.html`: 404 now; download errors opened in a browser (M12).
#[derive(Template)]
#[template(path = "error.html")]
pub struct ErrorPage {
    pub layout: Layout,
    pub status: u16,
    pub heading: &'static str,
    pub message: &'static str,
}

/// Render a template into a full HTML response with the page headers.
///
/// Rendering only fails on a bug in our templates (askama checks most of
/// them at compile time); the visitor then gets the usual JSON 500.
pub fn render(status: StatusCode, page: &impl Template) -> Response {
    match page.render() {
        Ok(html) => {
            // `Html` sets `Content-Type: text/html; charset=utf-8`.
            let mut response = (status, Html(html)).into_response();
            let headers = response.headers_mut();
            security::add_page_headers(headers);
            // Pages point at hashed files, so they must be revalidated each
            // time or a new build would never reach a returning visitor.
            headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
            response
        }
        Err(err) => {
            AppError::with_detail(ErrorCode::Internal, format!("template: {err}")).into_response()
        }
    }
}

/// `GET /`
pub async fn home() -> Response {
    render(
        StatusCode::OK,
        &HomePage {
            layout: Layout::new(),
        },
    )
}

/// The HTML 404 for paths a person might open in a browser.
pub fn not_found_page() -> Response {
    render(
        StatusCode::NOT_FOUND,
        &ErrorPage {
            layout: Layout::new(),
            status: 404,
            heading: "Không tìm thấy trang",
            message: "Đường dẫn này không có trên PasteGo. Về trang chủ để dán link video.",
        },
    )
}

/// Middleware for `/dl` and `/zip`: when a **person opened the link in the
/// browser** (tapped a download button, opened an old link from history)
/// and it fails, answer with a readable page instead of raw JSON. Requests
/// made by our own JavaScript (`fetch`) still get the JSON error.
pub async fn html_errors_for_browsers(request: Request, next: Next) -> Response {
    let navigation = is_browser_navigation(request.headers());
    let response = next.run(request).await;
    if !navigation {
        return response;
    }
    let Some(&code) = response.extensions().get::<ErrorCode>() else {
        return response; // a file, or an error without our code
    };
    let (heading, message) = download_error_text(code);
    let mut page = render(
        response.status(),
        &ErrorPage {
            layout: Layout::new(),
            status: response.status().as_u16(),
            heading,
            message,
        },
    );
    if let Some(retry) = response.headers().get(header::RETRY_AFTER) {
        page.headers_mut()
            .insert(header::RETRY_AFTER, retry.clone());
    }
    page
}

/// "Is this the browser loading a page?" — `Sec-Fetch-Mode: navigate` (all
/// current browsers), or for old ones, an `Accept` asking for HTML. `fetch()`
/// sends `cors`/`same-origin` and `Accept: */*`.
fn is_browser_navigation(headers: &HeaderMap) -> bool {
    let get = |name| headers.get(name).and_then(|v| v.to_str().ok());
    match get("sec-fetch-mode") {
        Some(mode) => mode == "navigate",
        None => get("accept").is_some_and(|accept| accept.contains("text/html")),
    }
}

/// Heading + advice for a failed download, in the words of a person.
fn download_error_text(code: ErrorCode) -> (&'static str, &'static str) {
    match code {
        ErrorCode::TokenExpired => (
            "Link tải đã hết hạn",
            "Link tải chỉ dùng được trong 60 phút. Về trang chủ, dán lại link bài đăng để lấy link mới.",
        ),
        ErrorCode::InvalidToken => (
            "Link tải không hợp lệ",
            "Link có thể đã bị cắt mất một phần. Về trang chủ, dán lại link bài đăng để lấy link mới.",
        ),
        ErrorCode::TooManyDownloads => (
            "Đang tải nhiều file cùng lúc",
            "Chờ các file đang tải xong rồi thử lại.",
        ),
        ErrorCode::TooLarge => (
            "File quá lớn",
            "File này vượt giới hạn dung lượng của PasteGo. Thử chọn chất lượng thấp hơn.",
        ),
        ErrorCode::Busy | ErrorCode::RateLimited => (
            "Máy chủ đang bận",
            "Thử lại sau ít phút, hoặc chọn bản không phải HD.",
        ),
        other => (
            other.user_message(),
            "Về trang chủ, dán lại link bài đăng rồi thử lại.",
        ),
    }
}

/// `GET /static/{file}` — hashed files, cached forever by browsers.
pub async fn asset(Path(file): Path<String>) -> Response {
    let Some(asset) = assets::find(&file) else {
        let mut response = StatusCode::NOT_FOUND.into_response();
        security::add_nosniff(response.headers_mut());
        return response;
    };
    let mut response = asset.bytes.into_response();
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(asset.content_type),
    );
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=31536000, immutable"),
    );
    security::add_nosniff(headers);
    response
}
