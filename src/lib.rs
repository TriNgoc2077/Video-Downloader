//! PasteGo server library.
//!
//! `main.rs` only starts the process; everything else lives here so that
//! integration tests (in `tests/`) can build the exact same app.

pub mod access;
pub mod assets;
pub mod cache;
pub mod config;
pub mod error;
pub mod extractor;
pub mod filename;
pub mod i18n;
pub mod limits;
pub mod model;
pub mod page_cache;
pub mod platform;
pub mod readiness;
pub mod routes;
pub mod security;
pub mod site;
pub mod stream;
pub mod takedown;
pub mod text;
pub mod token;

use std::sync::Arc;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::middleware::{from_fn, from_fn_with_state};
use axum::routing::{get, post};
use tower_http::compression::CompressionLayer;

use crate::access::AccessGate;
use crate::cache::{MediaCache, ShortLinkCache};
use crate::config::Config;
use crate::extractor::SharedExtractor;
use crate::limits::RequestLimits;
use crate::page_cache::PageCache;
use crate::platform::{HttpRedirects, REDIRECT_TIMEOUT};
use crate::readiness::Readiness;
use crate::routes::seo::SeoFiles;
use crate::site::Site;
use crate::stream::{CdnPolicy, Streamer};
use crate::takedown::Takedowns;
use crate::token::Tokens;

/// Shared state handed to every request handler.
///
/// Cloning it is cheap: every field is an `Arc` or a handle around one, so all
/// requests share the same config, extractor, caches, keys and download client.
#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub extractor: SharedExtractor,
    pub redirects: HttpRedirects,
    pub tokens: Arc<Tokens>,
    pub cache: MediaCache,
    pub short_links: ShortLinkCache,
    pub streamer: Arc<Streamer>,
    pub limits: Arc<RequestLimits>,
    pub readiness: Readiness,
    /// Base URL, contact email, operator name: what pages print.
    pub site: Arc<Site>,
    /// Every page of `site::PAGES`, rendered at startup.
    pub pages: Arc<PageCache>,
    /// `robots.txt` + `sitemap.xml`, built at startup.
    pub seo: Arc<SeoFiles>,
    /// Posts removed after a copyright request.
    pub takedowns: Arc<Takedowns>,
    /// Private mode: who may get an answer at all.
    pub access: Arc<AccessGate>,
}

impl AppState {
    /// The real thing: yt-dlp + gallery-dl as configured.
    pub fn new(config: Config) -> Result<Self, reqwest::Error> {
        let extractor = Arc::new(extractor::Router::from_config(&config));
        Self::with_extractor(config, extractor)
    }

    /// Same, with any extractor (tests pass a `FakeExtractor`).
    pub fn with_extractor(
        config: Config,
        extractor: SharedExtractor,
    ) -> Result<Self, reqwest::Error> {
        let site = Site::from_config(&config);
        Ok(Self {
            pages: Arc::new(PageCache::build(&site)),
            seo: Arc::new(SeoFiles::build(&site)),
            site: Arc::new(site),
            takedowns: Arc::new(match &config.takedown_file {
                Some(file) => Takedowns::from_file(file),
                None => Takedowns::none(),
            }),
            access: Arc::new(AccessGate::new(config.access_key.as_deref())),
            tokens: Arc::new(Tokens::from_config(&config)),
            redirects: HttpRedirects::new(REDIRECT_TIMEOUT)?,
            cache: MediaCache::new(),
            short_links: ShortLinkCache::new(),
            streamer: Arc::new(Streamer::new(&config, CdnPolicy::production())?),
            limits: Arc::new(RequestLimits::new(&config)),
            readiness: Readiness::from_config(&config),
            extractor,
            config: Arc::new(config),
        })
    }
}

/// `/api/resolve` bodies are small: `{"url": "…"}` holding a link or a
/// pasted message (the page caps the box at 4000 characters, ≤ 12 KB UTF-8,
/// see [`platform::MAX_MESSAGE_LEN`]).
pub const MAX_RESOLVE_BODY: usize = 16 * 1024;

/// Build the router with all routes. Used by `main` and by tests.
///
/// Layers wrap from the outside in: `access::gate` (private mode: is this
/// an unlocked browser?) runs first, then `identify` (who is the client?),
/// then the per-route limits, then the handler.
///
/// Compression (gzip/br) wraps **only** the pages and `/static` files. It
/// must never wrap `/dl` or `/zip`: compressing a stream breaks `Range` and
/// `Content-Length`, and videos do not shrink anyway. Deliberately absent
/// everywhere: URI request logging (the URI of a download *is* its token).
pub fn build_app(state: AppState) -> Router {
    // Every page of the site list gets its route from the list itself, so a
    // page cannot exist without being in the sitemap / footer / tests.
    let pages = site::PAGES
        .iter()
        .fold(Router::new(), |router, page| {
            router.route(page.path, get(routes::pages::site_page))
        })
        .route("/share", get(routes::pages::share))
        .route("/lang/{code}", get(i18n::switch))
        .route("/robots.txt", get(routes::seo::robots))
        .route("/sitemap.xml", get(routes::seo::sitemap))
        .route("/manifest.webmanifest", get(routes::pwa::manifest))
        .route("/sw.js", get(routes::pwa::service_worker))
        .route("/static/{file}", get(routes::pages::asset))
        .layer(CompressionLayer::new());
    let resolve = Router::new()
        .route("/api/resolve", post(routes::api::resolve))
        .layer(DefaultBodyLimit::max(MAX_RESOLVE_BODY))
        .route_layer(from_fn_with_state(state.clone(), limits::limit_resolve));
    let downloads = Router::new()
        .route("/dl/{token}", get(routes::download::download))
        .route("/zip/{token}", get(routes::zip::download_all))
        .route_layer(from_fn_with_state(state.clone(), limits::limit_streams))
        // Outside the limit, so its 429 also becomes a page for a person.
        .layer(from_fn(routes::pages::html_errors_for_browsers));
    Router::new()
        .route("/healthz", get(routes::health::healthz))
        .route("/readyz", get(routes::health::readyz))
        .merge(pages)
        .merge(resolve)
        .merge(downloads)
        .fallback(routes::not_found)
        // JSON errors in the visitor's language (rate limits included).
        .layer(from_fn(i18n::localize_errors))
        .layer(from_fn_with_state(state.clone(), limits::identify))
        // Outermost: a turned-away request touches nothing else.
        .layer(from_fn_with_state(state.clone(), access::gate))
        .with_state(state)
}
