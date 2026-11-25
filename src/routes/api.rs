//! `POST /api/resolve` — paste a link, get the download options (system-design §6).
//!
//! ```text
//! {"url": "..."} ─► platform::resolve (validate, clean, open short links)
//!                ─► cache / extractor ─► MediaInfo
//!                ─► one token per option ─► ResolveResponse
//! ```
//!
//! The response is built from its **own** types below. `MediaInfo` itself is
//! never sent: it contains CDN URLs and TikTok cookies, which must only ever
//! reach the browser sealed inside tokens (§8).

use axum::Json;
use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};

use crate::AppState;
use crate::error::{AppError, ErrorCode};
use crate::filename::{download_name, zip_name};
use crate::model::{Compat, MediaInfo, MediaItem, MediaKind, Source};
use crate::platform::{self, NormalizedUrl, Platform};
use crate::token::{Job, TOKEN_TTL, ZipEntry};

#[derive(Debug, Deserialize)]
pub struct ResolveRequest {
    /// A link, or a whole message containing one (field name kept from Phase 1).
    pub url: String,
}

#[derive(Debug, Serialize)]
pub struct ResolveResponse {
    /// The link we took from the pasted text (cleaned, short links not yet
    /// opened), so the page can show "Đã lấy link: …" — it matches what the
    /// person sees in their message.
    pub url: String,
    pub platform: Platform,
    pub id: String,
    pub title: Option<String>,
    pub author: Option<String>,
    pub duration: Option<f64>,
    pub items: Vec<ItemResponse>,
    /// "Download all" as one ZIP; only when the post has 2+ files.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zip_url: Option<String>,
    /// Seconds the `download_url`s / `zip_url` stay valid.
    pub expires_in: u64,
}

#[derive(Debug, Serialize)]
pub struct ItemResponse {
    pub index: usize,
    pub kind: MediaKind,
    /// Direct CDN link for the preview image (embeddable, Phase 0 §4.3).
    pub thumbnail_url: Option<String>,
    pub formats: Vec<FormatResponse>,
}

#[derive(Debug, Serialize)]
pub struct FormatResponse {
    pub label: String,
    pub ext: String,
    pub resolution: Option<u32>,
    pub filesize: Option<u64>,
    pub has_audio: bool,
    pub compat: Compat,
    /// `/dl/<token>`
    pub download_url: String,
}

/// `POST /api/resolve`
pub async fn resolve(
    State(state): State<AppState>,
    body: Result<Json<ResolveRequest>, JsonRejection>,
) -> Result<Json<ResolveResponse>, AppError> {
    // A missing/broken body gets our usual JSON error, not axum's plain text.
    let Json(request) = body.map_err(|e| {
        let code = if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
            ErrorCode::TooLarge
        } else {
            ErrorCode::InvalidUrl
        };
        AppError::with_detail(code, e.body_text())
    })?;

    // One time limit for everything below (short link + extraction).
    tokio::time::timeout(
        state.config.resolve_timeout,
        resolve_link(&state, &request.url),
    )
    .await
    .map_err(|_| AppError::with_detail(ErrorCode::Timeout, "resolve took too long"))?
}

async fn resolve_link(state: &AppState, text: &str) -> Result<Json<ResolveResponse>, AppError> {
    // A bare link or a whole message: take the first supported link in it.
    let found = platform::extract_url(text)?;
    let url = state
        .short_links
        .expand(found.clone(), &state.redirects)
        .await?;
    let (info, cache_hit) = state.cache.get_or_extract(&url, &state.extractor).await?;
    // Checked on the id the extractor found (also on a cache hit), so every
    // way of writing a link to the post — short links included — is caught.
    if state.takedowns.contains(info.platform, &info.id) {
        tracing::info!(platform = ?info.platform, "post on the takedown list");
        return Err(AppError::new(ErrorCode::ContentRemoved));
    }
    tracing::info!(
        platform = ?info.platform,
        kind = ?url.kind(),
        items = info.items.len(),
        cache_hit,
        "resolved"
    );
    Ok(Json(build_response(&info, &found, state)))
}

fn build_response(info: &MediaInfo, found: &NormalizedUrl, state: &AppState) -> ResolveResponse {
    let items = info
        .items
        .iter()
        .map(|item| ItemResponse {
            index: item.index,
            kind: item.kind,
            thumbnail_url: item.thumbnail.as_ref().map(|t| t.url.to_string()),
            formats: item
                .formats
                .iter()
                .map(|format| {
                    let job = Job::File {
                        source: format.source.clone(),
                        filename: download_name(info, item, format),
                        kind: item.kind,
                    };
                    FormatResponse {
                        label: format.label.clone(),
                        ext: format.ext.clone(),
                        resolution: format.resolution,
                        filesize: format.filesize,
                        has_audio: format.has_audio,
                        compat: format.compat,
                        download_url: format!("/dl/{}", state.tokens.issue(&job)),
                    }
                })
                .collect(),
        })
        .collect();

    let zip_url = zip_job(info).map(|job| format!("/zip/{}", state.tokens.issue(&job)));
    ResolveResponse {
        url: found.to_string(),
        platform: info.platform,
        id: info.id.clone(),
        title: info.title.clone(),
        author: info.author.clone(),
        duration: info.duration,
        items,
        zip_url,
        expires_in: TOKEN_TTL.as_secs(),
    }
}

/// "Download all": the first plain-file option of every item. Items that only
/// have an ffmpeg-joined option (rare: DASH-only video) are left out, since a
/// ZIP holds plain files only (M7). `None` when fewer than 2 files remain.
fn zip_job(info: &MediaInfo) -> Option<Job> {
    let entries: Vec<ZipEntry> = info
        .items
        .iter()
        .filter_map(|item| {
            let format = item
                .formats
                .iter()
                .find(|f| matches!(f.source, Source::Direct(_)))?;
            let Source::Direct(remote) = &format.source else {
                return None;
            };
            Some(ZipEntry {
                name: zip_entry_name(item, &format.ext),
                remote: remote.clone(),
            })
        })
        .collect();
    (entries.len() >= 2).then(|| Job::Zip {
        filename: zip_name(info),
        entries,
    })
}

/// `01.jpg`, `02.mp4`, … and `audio.mp3`. Never built from titles.
fn zip_entry_name(item: &MediaItem, ext: &str) -> String {
    match item.kind {
        MediaKind::Audio => format!("audio.{ext}"),
        MediaKind::Image | MediaKind::Video => format!("{:02}.{ext}", item.index + 1),
    }
}
