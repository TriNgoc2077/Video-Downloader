//! Liveness check: "is the process up and answering HTTP?"

use axum::Json;
use serde::Serialize;

#[derive(Serialize)]
pub struct Health {
    status: &'static str,
    version: &'static str,
}

/// `GET /healthz`
pub async fn healthz() -> Json<Health> {
    Json(Health {
        status: "ok",
        // Filled in at compile time from Cargo.toml.
        version: env!("CARGO_PKG_VERSION"),
    })
}
