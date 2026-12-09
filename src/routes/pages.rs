//! HTML pages (rendered on the server with askama) and `/static/…` files.

use askama::Template;
use axum::extract::{Path, RawQuery, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, Uri, header};
use axum::middleware::Next;
use axum::response::{Html, IntoResponse, Response};
use serde_json::json;

use crate::AppState;
use crate::assets;
use crate::error::{AppError, ErrorCode};
use crate::i18n::{Lang, Tr};
use crate::platform;
use crate::security;
use crate::site::{self, FooterColumn, Page, Site};
use crate::text::Text;

/// What every page needs from the server: the inlined CSS + theme script, the
/// URLs of the hashed files, its title, description and search-engine tags.
/// Templates read it as `layout.…` (see `base.html`).
pub struct Layout {
    /// The language of this copy of the page (`<html lang>`, the texts).
    pub lang: Lang,
    /// The short texts of the frame in [`Self::lang`]: `layout.t.paste`…
    pub t: &'static Text,
    /// Where the `EN | VI` switch comes back to: this page, or `/` for
    /// pages outside [`site::PAGES`] (errors, `/share`).
    pub path: &'static str,
    /// "Trang chủ" / "Home", first step of the breadcrumb.
    pub home_name: &'static str,
    pub css: &'static str,
    pub theme_js: &'static str,
    pub app_js_url: &'static str,
    pub icon_url: &'static str,
    pub apple_icon_url: &'static str,
    pub title: String,
    pub description: String,
    /// `<meta name="robots" content="noindex">`: `/share`, `/offline`, errors.
    pub noindex: bool,
    /// Canonical + Open Graph + JSON-LD. Only for indexable pages: a
    /// `noindex` page that also names a canonical sends mixed signals.
    pub seo: Option<Seo>,
    /// Breadcrumb under the header ("Trang chủ › <name>"), sub-pages only.
    pub crumb: Option<&'static str>,
    pub footer: &'static [FooterColumn],
}

/// The search-engine and link-preview part of an indexable page.
pub struct Seo {
    /// Absolute URL of this page (`PUBLIC_BASE_URL` + path).
    pub canonical: String,
    /// Absolute URL of the 1200×630 share image.
    pub og_image: String,
    /// `<script type="application/ld+json">` bodies, already [`script_json`]-safe.
    pub jsonld: Vec<String>,
}

/// Size of `static/og/og-default.png` (`og:image:width` / `height`).
pub const OG_IMAGE_SIZE: (u32, u32) = (1200, 630);

impl Layout {
    fn base(lang: Lang, title: String, description: String) -> Self {
        Self {
            lang,
            t: lang.text(),
            path: site::HOME,
            home_name: site::page(site::HOME).name.get(lang),
            css: assets::CSS,
            theme_js: assets::THEME_JS,
            app_js_url: assets::url("app.js"),
            icon_url: assets::url("icon.svg"),
            apple_icon_url: assets::url("apple-touch-180.png"),
            title,
            description,
            noindex: true,
            seo: None,
            crumb: None,
            footer: site::footer(lang),
        }
    }

    /// A page of [`site::PAGES`], with everything its entry says.
    pub fn for_page(site: &Site, page: &'static Page, lang: Lang) -> Self {
        let mut layout = Self::base(
            lang,
            page.title.get(lang).to_owned(),
            page.description.get(lang).to_owned(),
        );
        layout.path = page.path;
        if !page.indexable {
            return layout;
        }
        layout.noindex = false;
        let mut jsonld = Vec::new();
        if page.path != site::HOME {
            layout.crumb = Some(page.name.get(lang));
            jsonld.push(script_json(&breadcrumb_jsonld(site, page, lang)));
        }
        layout.seo = Some(Seo {
            canonical: site.absolute(page.path),
            og_image: site.absolute(assets::url("og-default.png")),
            jsonld,
        });
        layout
    }

    /// A page outside [`site::PAGES`] (errors, `/share`): kept out of search.
    pub fn noindex(lang: Lang, title: impl Into<String>, description: impl Into<String>) -> Self {
        Self::base(lang, title.into(), description.into())
    }

    /// Add one JSON-LD block (indexable pages only; ignored otherwise).
    fn with_jsonld(mut self, value: &serde_json::Value) -> Self {
        if let Some(seo) = &mut self.seo {
            seo.jsonld.push(script_json(value));
        }
        self
    }
}

/// schema.org `BreadcrumbList`: Trang chủ › this page. Matches the breadcrumb
/// shown on the page (structured data must describe what people see).
fn breadcrumb_jsonld(site: &Site, page: &Page, lang: Lang) -> serde_json::Value {
    json!({
        "@context": "https://schema.org",
        "@type": "BreadcrumbList",
        "itemListElement": [
            { "@type": "ListItem", "position": 1, "name": site::page(site::HOME).name.get(lang), "item": site.absolute(site::HOME) },
            { "@type": "ListItem", "position": 2, "name": page.name.get(lang), "item": site.absolute(page.path) },
        ],
    })
}

/// schema.org `WebApplication` for the home page. Only facts: no ratings,
/// no user counts (Google treats invented ones as spam).
fn home_jsonld(site: &Site, lang: Lang) -> serde_json::Value {
    json!({
        "@context": "https://schema.org",
        "@type": "WebApplication",
        "name": "PasteGo",
        "url": site.absolute(site::HOME),
        "description": site::page(site::HOME).description.get(lang),
        "applicationCategory": "MultimediaApplication",
        "operatingSystem": "Any",
        "browserRequirements": "Requires JavaScript",
        "inLanguage": lang.code(),
        "isAccessibleForFree": true,
        "offers": { "@type": "Offer", "price": "0", "priceCurrency": "VND" },
    })
}

/// What `templates/_tool.html` (the paste box + results) needs. The home
/// page and the three platform pages each carry one.
pub struct Tool {
    /// `{"saveJs": "/static/save.<hash>.js"}` for the script, already made
    /// safe to sit inside `<script type="application/json">`.
    pub config_json: String,
    /// The `#pg-text` JSON (texts of `app.js` / `save.js`), same safety.
    pub text_json: String,
    /// Text already in the box (a link shared from another app).
    pub prefill: String,
    /// Start the analysis as soon as the page is ready (`/share`).
    pub autostart: bool,
    /// A message shown above the box from the start.
    pub notice: Option<&'static str>,
    /// Grey text in the empty box.
    pub placeholder: &'static str,
    /// The link in the "paste the whole message" tip.
    pub example: &'static str,
}

impl Tool {
    /// The box as on the home page: any platform.
    pub fn new(lang: Lang) -> Self {
        let config = json!({ "saveJs": assets::url("save.js") });
        let text = serde_json::to_value(lang.client()).expect("plain strings serialize");
        Self {
            config_json: script_json(&config),
            text_json: script_json(&text),
            prefill: String::new(),
            autostart: false,
            notice: None,
            placeholder: lang.text().placeholder,
            example: "https://vt.tiktok.com/ZSa1b2/",
        }
    }

    /// The box on a platform page: an example link of that platform. Links
    /// of the other platforms still work in it.
    pub fn for_platform(lang: Lang, placeholder: Tr, example: &'static str) -> Self {
        Self {
            placeholder: placeholder.get(lang),
            example,
            ..Self::new(lang)
        }
    }
}

/// A page written once per language: an enum with one variant per
/// language, each with its own template (askama renders the variant's).
/// `Name::new(layout, …)` picks the variant from `layout.lang`, so the
/// language is chosen in one place only.
macro_rules! page_in_both_languages {
    ($(#[$doc:meta])* $name:ident, $vi:literal, $en:literal $(, $field:ident: $ty:ty)* $(,)?) => {
        $(#[$doc])*
        #[derive(Template)]
        pub enum $name {
            #[template(path = $vi)]
            Vi { layout: Layout $(, $field: $ty)* },
            #[template(path = $en)]
            En { layout: Layout $(, $field: $ty)* },
        }

        impl $name {
            pub fn new(layout: Layout $(, $field: $ty)*) -> Self {
                match layout.lang {
                    Lang::Vi => Self::Vi { layout $(, $field)* },
                    Lang::En => Self::En { layout $(, $field)* },
                }
            }
        }
    };
}

page_in_both_languages!(
    /// The home page (also `/share`).
    HomePage, "home.html", "en/home.html", tool: Tool
);
page_in_both_languages!(TikTokPage, "landing/tiktok.html", "en/landing/tiktok.html", tool: Tool);
page_in_both_languages!(
    InstagramPage,
    "landing/instagram.html",
    "en/landing/instagram.html",
    tool: Tool
);
page_in_both_languages!(
    FacebookPage,
    "landing/facebook.html",
    "en/landing/facebook.html",
    tool: Tool
);
page_in_both_languages!(YouTubePage, "landing/youtube.html", "en/landing/youtube.html", tool: Tool);
page_in_both_languages!(XPage, "landing/x.html", "en/landing/x.html", tool: Tool);
page_in_both_languages!(FaqPage, "faq.html", "en/faq.html");
page_in_both_languages!(
    InstallPage,
    "install.html",
    "en/install.html",
    install_js_url: &'static str
);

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
    /// The FAQ answer about this error (`/cau-hoi-thuong-gap#…`), if any.
    pub more: Option<String>,
}

impl ErrorPage {
    fn new(lang: Lang, status: StatusCode, heading: &'static str, message: &'static str) -> Self {
        Self {
            layout: Layout::noindex(lang, format!("{heading} | PasteGo"), message),
            status: status.as_u16(),
            heading,
            message,
            more: None,
        }
    }
}

/// The FAQ answer (id in `templates/faq.html`) for a download error opened
/// in the browser.
fn faq_anchor(code: ErrorCode) -> Option<&'static str> {
    match code {
        ErrorCode::TokenExpired | ErrorCode::InvalidToken => Some("link-het-han"),
        ErrorCode::TooManyDownloads | ErrorCode::RateLimited => Some("qua-nhieu-luot"),
        ErrorCode::Busy | ErrorCode::UpstreamBlocked | ErrorCode::Timeout => Some("loi-tam-thoi"),
        ErrorCode::NotFound => Some("khong-tim-thay-bai"),
        ErrorCode::ContentRemoved => Some("da-bi-go"),
        _ => None,
    }
}

/// Render a template into a full HTML response with the page headers.
///
/// Rendering only fails on a bug in our templates (askama checks most of
/// them at compile time); the visitor then gets the usual JSON 500.
pub fn render(status: StatusCode, page: &impl Template) -> Response {
    match page.render() {
        Ok(html) => html_response(status, html),
        Err(err) => {
            AppError::with_detail(ErrorCode::Internal, format!("template: {err}")).into_response()
        }
    }
}

/// [`render`], telling the browser the language (`Content-Language`).
pub fn render_in(lang: Lang, status: StatusCode, page: &impl Template) -> Response {
    let mut response = render(status, page);
    set_content_language(response.headers_mut(), lang);
    response
}

/// `Content-Language: vi` / `en`.
pub fn set_content_language(headers: &mut HeaderMap, lang: Lang) {
    headers.insert(
        header::CONTENT_LANGUAGE,
        HeaderValue::from_static(lang.code()),
    );
}

/// HTML with the page headers.
pub fn html_response(status: StatusCode, html: impl Into<axum::body::Body>) -> Response {
    // `Html` sets `Content-Type: text/html; charset=utf-8`.
    let mut response = (status, Html(html.into())).into_response();
    add_html_headers(response.headers_mut());
    response
}

/// Security headers + `Cache-Control` for every page (also on a `304`).
pub fn add_html_headers(headers: &mut HeaderMap) {
    security::add_page_headers(headers);
    // Pages point at hashed files, so they must be revalidated each time or
    // a new build would never reach a returning visitor. Revalidating costs
    // little: the page cache answers `304` when nothing changed.
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    // One address, two languages (D35): caches must keep a copy per cookie
    // and browser language. Appended, so compression's own `Vary` stays.
    headers.append(
        header::VARY,
        HeaderValue::from_static("Cookie, Accept-Language"),
    );
}

/// Render one page of [`site::PAGES`]. Their content does not depend on the
/// request, so [`crate::page_cache`] calls this once per page at startup.
pub fn render_site_page(site: &Site, page: &'static Page, lang: Lang) -> askama::Result<String> {
    let layout = Layout::for_page(site, page, lang);
    match page.path {
        site::HOME => {
            let layout = layout.with_jsonld(&home_jsonld(site, lang));
            HomePage::new(layout, Tool::new(lang)).render()
        }
        site::INSTALL => InstallPage::new(layout, assets::url("install.js")).render(),
        site::OFFLINE => OfflinePage { layout }.render(),
        site::FAQ => FaqPage::new(layout).render(),
        site::TIKTOK => TikTokPage::new(
            layout,
            Tool::for_platform(
                lang,
                Tr {
                    vi: "Dán link TikTok, ví dụ https://vt.tiktok.com/…",
                    en: "Paste a TikTok link, e.g. https://vt.tiktok.com/…",
                },
                "https://vt.tiktok.com/ZSa1b2/",
            ),
        )
        .render(),
        site::INSTAGRAM => InstagramPage::new(
            layout,
            Tool::for_platform(
                lang,
                Tr {
                    vi: "Dán link Instagram, ví dụ https://www.instagram.com/reel/…",
                    en: "Paste an Instagram link, e.g. https://www.instagram.com/reel/…",
                },
                "https://www.instagram.com/reel/DAbC123xyz/",
            ),
        )
        .render(),
        site::FACEBOOK => FacebookPage::new(
            layout,
            Tool::for_platform(
                lang,
                Tr {
                    vi: "Dán link Facebook, ví dụ https://www.facebook.com/share/r/…",
                    en: "Paste a Facebook link, e.g. https://www.facebook.com/share/r/…",
                },
                "https://www.facebook.com/share/r/1AbCdEfGh/",
            ),
        )
        .render(),
        site::YOUTUBE => YouTubePage::new(
            layout,
            Tool::for_platform(
                lang,
                Tr {
                    vi: "Dán link YouTube, ví dụ https://youtube.com/shorts/…",
                    en: "Paste a YouTube link, e.g. https://youtube.com/shorts/…",
                },
                "https://youtube.com/shorts/AbCdEfGhIjK",
            ),
        )
        .render(),
        site::X => XPage::new(
            layout,
            Tool::for_platform(
                lang,
                Tr {
                    vi: "Dán link X, ví dụ https://x.com/…/status/…",
                    en: "Paste an X link, e.g. https://x.com/…/status/…",
                },
                "https://x.com/someone/status/1234567890123456789",
            ),
        )
        .render(),
        site::TERMS => TermsPage {
            layout,
            legal: Legal::new(site, page),
        }
        .render(),
        site::PRIVACY => PrivacyPage {
            layout,
            legal: Legal::new(site, page),
        }
        .render(),
        site::COPYRIGHT => CopyrightPage {
            layout,
            legal: Legal::new(site, page),
        }
        .render(),
        site::CONTACT => ContactPage {
            layout,
            legal: Legal::new(site, page),
        }
        .render(),
        other => panic!("no template for site page {other:?}"),
    }
}

/// What the legal pages print: who runs the site, how to reach them, the
/// limits in force and when the page last changed.
pub struct Legal<'a> {
    pub site: &'a Site,
    /// "25/11/2026"
    pub updated: String,
}

impl<'a> Legal<'a> {
    fn new(site: &'a Site, page: &Page) -> Self {
        Self {
            site,
            updated: site::vi_date(page.updated),
        }
    }
}

/// `templates/legal/terms.html`
#[derive(Template)]
#[template(path = "legal/terms.html")]
pub struct TermsPage<'a> {
    pub layout: Layout,
    pub legal: Legal<'a>,
}

/// `templates/legal/privacy.html`
#[derive(Template)]
#[template(path = "legal/privacy.html")]
pub struct PrivacyPage<'a> {
    pub layout: Layout,
    pub legal: Legal<'a>,
}

/// `templates/legal/copyright.html`
#[derive(Template)]
#[template(path = "legal/copyright.html")]
pub struct CopyrightPage<'a> {
    pub layout: Layout,
    pub legal: Legal<'a>,
}

/// `templates/legal/contact.html`
#[derive(Template)]
#[template(path = "legal/contact.html")]
pub struct ContactPage<'a> {
    pub layout: Layout,
    pub legal: Legal<'a>,
}

/// `GET` for every page of [`site::PAGES`]: the copy rendered at startup,
/// or `304 Not Modified` when the browser already has it.
pub async fn site_page(
    State(state): State<AppState>,
    lang: Lang,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    state
        .pages
        .respond(uri.path(), lang, &headers)
        .unwrap_or_else(|| not_found_page(lang))
}

/// `GET /share?url=…&text=…&title=…` — where Android sends "Share → PasteGo"
/// (manifest `share_target`).
///
/// Apps put the link in different fields, often inside a sentence, so all
/// three are searched with [`platform::extract_url`]. The page then starts
/// the usual analysis from JavaScript: it goes through `/api/resolve` and its
/// rate limit like any paste; nothing is fetched from here.
pub async fn share(lang: Lang, RawQuery(query): RawQuery) -> Response {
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

    // One person's shared link: same page as home, kept out of search.
    let home = site::page(site::HOME);
    let layout = Layout::noindex(lang, home.title.get(lang), home.description.get(lang));
    let mut tool = Tool::new(lang);
    match platform::extract_url(&shared) {
        Ok(link) => {
            tool.prefill = link.to_string();
            tool.autostart = true;
        }
        Err(_) => {
            tool.notice = Some(lang.text().share_no_link);
        }
    }
    render_in(lang, StatusCode::OK, &HomePage::new(layout, tool))
}

/// `templates/offline.html`
#[derive(Template)]
#[template(path = "offline.html")]
pub struct OfflinePage {
    pub layout: Layout,
}

/// The HTML 404 for paths a person might open in a browser.
pub fn not_found_page(lang: Lang) -> Response {
    let t = lang.text();
    render_in(
        lang,
        StatusCode::NOT_FOUND,
        &ErrorPage::new(
            lang,
            StatusCode::NOT_FOUND,
            t.not_found_heading,
            t.not_found_message,
        ),
    )
}

/// Middleware for `/dl` and `/zip`: when a **person opened the link in the
/// browser** (tapped a download button, opened an old link from history)
/// and it fails, answer with a readable page instead of raw JSON. Requests
/// made by our own JavaScript (`fetch`) still get the JSON error.
pub async fn html_errors_for_browsers(request: Request, next: Next) -> Response {
    let navigation = is_browser_navigation(request.headers());
    let lang = Lang::from_headers(request.headers());
    let response = next.run(request).await;
    if !navigation {
        return response;
    }
    let Some(&code) = response.extensions().get::<ErrorCode>() else {
        return response; // a file, or an error without our code
    };
    let (heading, message) = download_error_text(code, lang);
    let mut error_page = ErrorPage::new(lang, response.status(), heading, message);
    error_page.more = faq_anchor(code).map(|id| format!("{}#{id}", site::FAQ));
    let mut page = render_in(lang, response.status(), &error_page);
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
fn download_error_text(code: ErrorCode, lang: Lang) -> (&'static str, &'static str) {
    let retry_home = Tr {
        vi: "Về trang chủ, dán lại link bài đăng rồi thử lại.",
        en: "Go to the home page, paste the post link again and retry.",
    };
    let (heading, advice) = match code {
        ErrorCode::TokenExpired => (
            Tr {
                vi: "Link tải đã hết hạn",
                en: "This download link has expired",
            },
            Tr {
                vi: "Link tải chỉ dùng được trong 60 phút. Về trang chủ, dán lại link bài đăng để lấy link mới.",
                en: "Download links work for 60 minutes. Go to the home page and paste the post link again to get a new one.",
            },
        ),
        ErrorCode::InvalidToken => (
            Tr {
                vi: "Link tải không hợp lệ",
                en: "This download link is not valid",
            },
            Tr {
                vi: "Link có thể đã bị cắt mất một phần. Về trang chủ, dán lại link bài đăng để lấy link mới.",
                en: "Part of the link may be missing. Go to the home page and paste the post link again to get a new one.",
            },
        ),
        ErrorCode::TooManyDownloads => (
            Tr {
                vi: "Đang tải nhiều file cùng lúc",
                en: "Too many downloads at once",
            },
            Tr {
                vi: "Chờ các file đang tải xong rồi thử lại.",
                en: "Wait for the current downloads to finish, then try again.",
            },
        ),
        ErrorCode::TooLarge => (
            Tr {
                vi: "File quá lớn",
                en: "The file is too large",
            },
            Tr {
                vi: "File này vượt giới hạn dung lượng của PasteGo. Thử chọn chất lượng thấp hơn.",
                en: "This file is over PasteGo's size limit. Try a lower quality.",
            },
        ),
        ErrorCode::Busy | ErrorCode::RateLimited => (
            Tr {
                vi: "Máy chủ đang bận",
                en: "The server is busy",
            },
            Tr {
                vi: "Thử lại sau ít phút, hoặc chọn bản không phải HD.",
                en: "Try again in a few minutes, or pick a version that is not HD.",
            },
        ),
        other => {
            return (other.user_message(lang), retry_home.get(lang));
        }
    };
    (heading.get(lang), advice.get(lang))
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
