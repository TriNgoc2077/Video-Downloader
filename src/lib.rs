//! PasteGo server library.
//!
//! `main.rs` only starts the process; everything else lives here so that
//! integration tests (in `tests/`) can build the exact same app.

pub mod config;
pub mod error;
pub mod extractor;
pub mod filename;
pub mod model;
pub mod platform;
pub mod routes;
pub mod token;

use std::sync::Arc;

use axum::Router;
use axum::routing::get;

use crate::config::Config;

/// Shared state handed to every request handler.
///
/// `Arc` = shared, read-only ownership: cloning it is cheap (it only bumps a
/// counter), so every request can hold a handle to the same `Config`.
#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
}

impl AppState {
    pub fn new(config: Config) -> Self {
        Self {
            config: Arc::new(config),
        }
    }
}

/// Build the router with all routes. Used by `main` and by tests.
pub fn build_app(state: AppState) -> Router {
    Router::new()
        .route("/healthz", get(routes::health::healthz))
        .fallback(routes::not_found)
        .with_state(state)
}
