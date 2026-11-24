//! Remember recent extractions (system-design §4, §5.1).
//!
//! - Same post asked again within 10 minutes → answered from memory, yt-dlp
//!   does not run again (TikTok started answering 403 after ~6 runs in a few
//!   minutes during M3).
//! - Same post asked **at the same time** by many people → yt-dlp runs
//!   **once**; everyone waits for that one result ("single-flight").
//! - Failures are not remembered: the next request tries again.

use std::sync::Arc;
use std::time::Duration;

use moka::future::Cache;

use crate::extractor::{ExtractError, SharedExtractor};
use crate::model::MediaInfo;
use crate::platform::NormalizedUrl;

pub const CACHE_TTL: Duration = Duration::from_secs(10 * 60);
pub const CACHE_MAX_ENTRIES: u64 = 10_000;

/// Normalized URL (after short-link expansion) → extraction result.
#[derive(Clone)]
pub struct MediaCache {
    inner: Cache<String, Arc<MediaInfo>>,
}

impl MediaCache {
    pub fn new() -> Self {
        Self {
            inner: Cache::builder()
                .max_capacity(CACHE_MAX_ENTRIES)
                .time_to_live(CACHE_TTL)
                .build(),
        }
    }

    /// The cached result for `url`, or run `extractor` (once, however many
    /// requests ask at the same moment). Returns whether it was a cache hit.
    pub async fn get_or_extract(
        &self,
        url: &NormalizedUrl,
        extractor: &SharedExtractor,
    ) -> Result<(Arc<MediaInfo>, bool), ExtractError> {
        let key = url.as_str().to_string();
        if let Some(info) = self.inner.get(&key).await {
            return Ok((info, true));
        }
        self.inner
            .try_get_with(key, async {
                extractor.extract_boxed(url).await.map(Arc::new)
            })
            .await
            .map(|info| (info, false))
            // Every waiting request gets the same shared error; give each its own copy.
            .map_err(|shared| (*shared).clone())
    }
}

impl Default for MediaCache {
    fn default() -> Self {
        Self::new()
    }
}
