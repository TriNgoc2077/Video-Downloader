//! HTML pages (rendered on the server with askama) and `/static/…` files.

use askama::Template;
use axum::extract::{Path, RawQuery, Request};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{Html, IntoResponse, Response};

use crate::assets;
use crate::error::{AppError, ErrorCode};
use crate::platform;
use crate::security;

/// What every page needs from the server: the inlined CSS + theme script, the URLs of
/// the hashed files. Templates read it as `layout.…` (see `base.html`).
pub struct Layout {
    pub css: &'static str,
    pub theme_js: &'static str,
    pub app_js_url: &'static str,
    pub icon_url: &'static str,
    pub apple_icon_url: &'static str,
}

impl Layout {
    pub fn new() -> Self {
        Self {
            css: assets::CSS,
            theme_js: assets::THEME_JS,
            app_js_url: assets::url("app.js"),
            icon_url: assets::url("icon.svg"),
            apple_icon_url: assets::url("apple-touch-180.png"),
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
    /// `{"saveJs": "/static/save.<hash>.js"}` for the script, already made
    /// safe to sit inside `<script type="application/json">`.
    pub config_json: String,
    /// Text already in the box (a link shared from another app).
    pub prefill: String,
    /// Start the analysis as soon as the page is ready (`/share`).
    pub autostart: bool,
    /// A message shown above the box from the start.
    pub notice: Option<&'static str>,
    /// `/share?…` pages are one person's shared link: keep them out of search.
    pub noindex: bool,
}

impl HomePage {
    pub fn new() -> Self {
        let config = serde_json::json!({ "saveJs": assets::url("save.js") });
        Self {
            layout: Layout::new(),
            config_json: script_json(&config),
            prefill: String::new(),
            autostart: false,
            notice: None,
            noindex: false,
        }
    }
}

impl Default for HomePage {
    fn default() -> Self {
        Self::new()
    }
}

/// JSON text that can sit inside `<script type="application/json">…</script>`.
///
/// JSON itself allows `</script>` inside a string, but the HTML parser would
/// end the element there. Writing every `<` as `\u003c` (same string for a
/// JSON reader) makes that impossible, whatever the values are.
pub fn script_json(value: &serde_json::Value) -> String {
    value.to_string().replace('<', "\\u003c")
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
    render(StatusCode::OK, &HomePage::new())
}

/// `GET /share?url=…&text=…&title=…` — where Android sends "Share → PasteGo"
/// (manifest `share_target`).
///
/// Apps put the link in different fields, often inside a sentence, so all
/// three are searched with [`platform::extract_url`]. The page then starts
/// the usual analysis from JavaScript: it goes through `/api/resolve` and its
/// rate limit like any paste; nothing is fetched from here.
pub async fn share(RawQuery(query): RawQuery) -> Response {
    let mut fields = [None, None, None]; // url, text, title
    for (key, value) in url::form_urlencoded::parse(query.unwrap_or_default().as_bytes()) {
        let slot = match key.as_ref() {
            "url" => 0,
            "text" => 1,
            "title" => 2,
            _ => continue,
        };
        fields[slot] = Some(value.into_owned());
    }
    let shared = fields.into_iter().flatten().collect::<Vec<_>>().join("\n");

    let mut page = HomePage::new();
    page.noindex = true;
    match platform::extract_url(&shared) {
        Ok(link) => {
            page.prefill = link.to_string();
            page.autostart = true;
        }
        Err(_) => {
            page.notice = Some(
                "Không tìm thấy link Instagram, Facebook hoặc TikTok trong nội dung được chia sẻ.",
            );
        }
    }
    render(StatusCode::OK, &page)
}

/// `templates/install.html`
#[derive(Template)]
#[template(path = "install.html")]
pub struct InstallPage {
    pub layout: Layout,
    pub install_js_url: &'static str,
}

/// `GET /huong-dan-cai-dat` — how to add PasteGo to the home screen.
/// Both guides are in the HTML (search engines, no JavaScript);
/// `install.js` only opens the one for this device.
pub async fn install() -> Response {
    render(
        StatusCode::OK,
        &InstallPage {
            layout: Layout::new(),
            install_js_url: assets::url("install.js"),
        },
    )
}

/// `templates/offline.html`
#[derive(Template)]
#[template(path = "offline.html")]
pub struct OfflinePage {
    pub layout: Layout,
}

/// `GET /offline` — what the service worker shows when there is no network.
pub async fn offline() -> Response {
    render(
        StatusCode::OK,
        &OfflinePage {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_json_cannot_close_the_script_element() {
        let value = serde_json::json!({ "x": "</script><script>alert(1)</script>" });
        let text = script_json(&value);
        assert!(!text.contains('<'));
        let back: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(back, value, "still the same JSON");
    }
}
