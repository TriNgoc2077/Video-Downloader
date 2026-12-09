//! HTTP handlers, grouped by area.

pub mod api;
pub mod download;
pub mod health;
pub mod pages;
pub mod pwa;
pub mod seo;
pub mod zip;

use axum::http::Uri;
use axum::response::{IntoResponse, Response};

use crate::error::{AppError, ErrorCode};
use crate::i18n::Lang;

/// Any path that matches no route.
///
/// Machine paths (`/api/…`, `/dl/…`, `/zip/…`) keep the JSON `NOT_FOUND`
/// error that scripts expect; everything else is a page a person may have
/// typed, so it gets the HTML 404 page.
pub async fn not_found(lang: Lang, uri: Uri) -> Response {
    if is_machine_path(uri.path()) {
        AppError::new(ErrorCode::NotFound).into_response()
    } else {
        pages::not_found_page(lang)
    }
}

/// `/api`, `/api/…`, `/dl/…`, `/zip/…` (but not `/apiary`).
fn is_machine_path(path: &str) -> bool {
    ["/api", "/dl", "/zip"].iter().any(|prefix| {
        path.strip_prefix(prefix)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn machine_paths() {
        for path in ["/api", "/api/", "/api/khong-co", "/dl/x/y", "/zip"] {
            assert!(is_machine_path(path), "{path}");
        }
        for path in ["/", "/khong-co", "/apiary", "/dlx", "/static/x.js"] {
            assert!(!is_machine_path(path), "{path}");
        }
    }
}
