//! HTTP handlers, grouped by area.

pub mod api;
pub mod download;
pub mod health;
pub mod zip;

use crate::error::{AppError, ErrorCode};

/// Any path that matches no route gets the standard JSON `NOT_FOUND` error.
pub async fn not_found() -> AppError {
    AppError::new(ErrorCode::NotFound)
}
