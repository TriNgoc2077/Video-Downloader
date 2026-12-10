//! English and Vietnamese (M34, D35).
//!
//! Every request gets one [`Lang`]:
//! 1. the `pg_lang` cookie (`vi` / `en`), set by the `EN | VI` switch;
//! 2. else the browser's first `Accept-Language` tag: `vi…` → Vietnamese,
//!    anything else → English;
//! 3. else (no header, e.g. scripts and our tests) Vietnamese, as before.
//!
//! Pages keep one address for both languages; the switch is a plain link to
//! `/lang/en?next=/the/page`, which sets the cookie and goes back.

use axum::extract::{FromRequestParts, Path, RawQuery, Request, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::AppState;
use crate::access;
use crate::error::{self, ErrorCode};
use crate::site;
use crate::text::{self, ClientText, Text};

/// Name of the language cookie.
pub const COOKIE_NAME: &str = "pg_lang";

/// How long the choice is remembered: one year, in seconds.
pub const COOKIE_MAX_AGE: u32 = 365 * 24 * 60 * 60;

/// A language of the site.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lang {
    Vi,
    En,
}

impl Lang {
    /// Both languages, Vietnamese first (the page cache renders each).
    pub const ALL: [Self; 2] = [Self::Vi, Self::En];

    /// `"vi"` / `"en"`: cookie value, `<html lang>`, `/lang/{code}`.
    pub fn code(self) -> &'static str {
        match self {
            Self::Vi => "vi",
            Self::En => "en",
        }
    }

    /// The language named by `code`, if it is one of ours.
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "vi" => Some(Self::Vi),
            "en" => Some(Self::En),
            _ => None,
        }
    }

    /// For templates: `{% if layout.lang.is_en() %}`.
    pub fn is_en(self) -> bool {
        self == Self::En
    }

    /// The language for a request (see the module comment for the order).
    pub fn from_headers(headers: &HeaderMap) -> Self {
        if let Some(lang) = access::cookie(headers, COOKIE_NAME).and_then(Self::from_code) {
            return lang;
        }
        let first_tag = headers
            .get(header::ACCEPT_LANGUAGE)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.split(',').next())
            .and_then(|tag| tag.split(';').next())
            .map(|tag| tag.trim().to_ascii_lowercase())
            .unwrap_or_default();
        if first_tag.is_empty() || first_tag == "vi" || first_tag.starts_with("vi-") {
            Self::Vi
        } else {
            Self::En
        }
    }

    /// The short texts of the page frame in this language.
    pub fn text(self) -> &'static Text {
        match self {
            Self::Vi => &text::VI,
            Self::En => &text::EN,
        }
    }

    /// The texts `app.js` / `save.js` show, in this language.
    pub fn client(self) -> &'static ClientText {
        match self {
            Self::Vi => &text::CLIENT_VI,
            Self::En => &text::CLIENT_EN,
        }
    }
}

/// Lets a handler take `lang: Lang` as an argument. Never fails: every
/// request has a language.
impl<S: Send + Sync> FromRequestParts<S> for Lang {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        Ok(Self::from_headers(&parts.headers))
    }
}

/// One text in both languages.
#[derive(Debug, Clone, Copy)]
pub struct Tr {
    pub vi: &'static str,
    pub en: &'static str,
}

impl Tr {
    pub fn get(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Vi => self.vi,
            Lang::En => self.en,
        }
    }
}

/// Where the switch may send you back to: a page of [`site::PAGES`], or `/`.
///
/// A whitelist, not a filter: `next` comes from the address bar, and a
/// filter on `//` or `\` misses tricks such as `/%09/evil.com` (browsers
/// drop the tab and read `//evil.com`, another site).
pub fn safe_next(next: &str) -> &'static str {
    site::PAGES
        .iter()
        .find(|page| page.path == next)
        .map_or(site::HOME, |page| page.path)
}

/// `GET /lang/{vi|en}?next=/page` — remember the choice, go back to the page.
pub async fn switch(
    State(state): State<AppState>,
    Path(code): Path<String>,
    RawQuery(query): RawQuery,
) -> Response {
    let Some(lang) = Lang::from_code(&code) else {
        return crate::routes::pages::not_found_page(Lang::Vi);
    };
    let next = url::form_urlencoded::parse(query.unwrap_or_default().as_bytes())
        .find(|(key, _)| key == "next")
        .map(|(_, value)| value.into_owned())
        .unwrap_or_default();
    let next = safe_next(&next);

    // `Secure` only on https: browsers may refuse a Secure cookie from the
    // plain-http test server, and the choice of language is no secret.
    let secure = if state.config.public_base_url.starts_with("https://") {
        "; Secure"
    } else {
        ""
    };
    let cookie = format!(
        "{COOKIE_NAME}={}; Path=/; Max-Age={COOKIE_MAX_AGE}; HttpOnly; SameSite=Lax{secure}",
        lang.code()
    );
    let mut response = StatusCode::SEE_OTHER.into_response();
    let headers = response.headers_mut();
    headers.insert(header::LOCATION, HeaderValue::from_static(next));
    headers.insert(
        header::SET_COOKIE,
        HeaderValue::from_str(&cookie).expect("cookie is plain ASCII"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

/// Middleware: JSON errors (`{"error": {"code", "message"}}`) in the
/// request's language. Handlers and limits build them in Vietnamese;
/// for English the body is rebuilt here, other headers (`Retry-After`…)
/// are kept.
pub async fn localize_errors(request: Request, next: Next) -> Response {
    let lang = Lang::from_headers(request.headers());
    let response = next.run(request).await;
    if lang == Lang::Vi {
        return response;
    }
    let Some(&code) = response.extensions().get::<ErrorCode>() else {
        return response;
    };
    let is_json = response
        .headers()
        .get(header::CONTENT_TYPE)
        .is_some_and(|v| v.as_bytes().starts_with(b"application/json"));
    if !is_json {
        return response; // an HTML error page, already in the right language
    }
    let (mut parts, _) = response.into_parts();
    parts.headers.remove(header::CONTENT_LENGTH);
    parts.headers.remove(header::CONTENT_ENCODING); // the new body is not compressed
    Response::from_parts(parts, error::json_body(code, lang).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(header::HeaderName, &str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.append(name, HeaderValue::from_str(value).unwrap());
        }
        map
    }

    #[test]
    fn cookie_wins_over_the_browser() {
        let h = headers(&[
            (header::COOKIE, "a=1; pg_lang=en; b=2"),
            (header::ACCEPT_LANGUAGE, "vi-VN,vi;q=0.9"),
        ]);
        assert_eq!(Lang::from_headers(&h), Lang::En);
        let h = headers(&[
            (header::COOKIE, "pg_lang=vi"),
            (header::ACCEPT_LANGUAGE, "en-US"),
        ]);
        assert_eq!(Lang::from_headers(&h), Lang::Vi);
    }

    #[test]
    fn browser_language_without_a_cookie() {
        for (accept, lang) in [
            ("vi-VN,vi;q=0.9,en;q=0.8", Lang::Vi),
            ("vi", Lang::Vi),
            ("VI-vn", Lang::Vi),
            ("en-US,vi;q=0.8", Lang::En),
            ("fr-FR", Lang::En),
            ("*", Lang::En),
            ("vie", Lang::En),
            ("", Lang::Vi),
        ] {
            let h = headers(&[(header::ACCEPT_LANGUAGE, accept)]);
            assert_eq!(Lang::from_headers(&h), lang, "{accept:?}");
        }
        assert_eq!(Lang::from_headers(&HeaderMap::new()), Lang::Vi);
    }

    #[test]
    fn a_strange_cookie_is_ignored() {
        let h = headers(&[
            (header::COOKIE, "pg_lang=fr"),
            (header::ACCEPT_LANGUAGE, "en"),
        ]);
        assert_eq!(Lang::from_headers(&h), Lang::En);
        let h = headers(&[(header::COOKIE, "pg_lang=")]);
        assert_eq!(Lang::from_headers(&h), Lang::Vi);
    }

    #[test]
    fn next_only_names_our_own_pages() {
        assert_eq!(safe_next("/tai-video-x"), "/tai-video-x");
        assert_eq!(safe_next("/"), "/");
        for bad in [
            "",
            "//evil.com",
            "https://evil.com",
            "/\\evil.com",
            "/\t/evil.com",
            "/%09/evil.com",
            "/tai-video-x?x=1",
            "/khong-co",
            "/share",
            "/dl/abc",
        ] {
            assert_eq!(safe_next(bad), "/", "{bad:?}");
        }
    }

    #[test]
    fn codes_round_trip() {
        for lang in Lang::ALL {
            assert_eq!(Lang::from_code(lang.code()), Some(lang));
        }
    }
}
