//! HTML pages (rendered on the server with askama) and `/static/…` files.

use askama::Template;
use axum::extract::Path;
use axum::http::{HeaderValue, StatusCode, header};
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
