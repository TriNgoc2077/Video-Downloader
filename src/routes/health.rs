//! Liveness (`/healthz`: "is the process up and answering HTTP?") and
//! readiness (`/readyz`: "can it actually extract and download?").

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use serde::Serialize;

use crate::AppState;
use crate::readiness::ToolStatus;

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

#[derive(Serialize)]
pub struct Ready {
    status: &'static str,
    /// Tool name → result of its latest check (no paths: those stay private).
    tools: BTreeMap<&'static str, ToolStatus>,
}

/// `GET /readyz` — 200 when yt-dlp, gallery-dl and ffmpeg all passed their
/// latest background check, 503 otherwise (including "not checked yet").
/// Only reads stored results; never starts a process.
pub async fn readyz(State(state): State<AppState>) -> (StatusCode, Json<Ready>) {
    let ready = state.readiness.is_ready();
    let body = Ready {
        status: if ready { "ready" } else { "not_ready" },
        tools: state.readiness.statuses().into_iter().collect(),
    };
    let code = if ready {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    (code, Json(body))
}
