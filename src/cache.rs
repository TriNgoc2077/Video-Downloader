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

use crate::error::AppError;
use crate::extractor::{ExtractError, SharedExtractor};
use crate::model::MediaInfo;
use crate::platform::{self, NormalizedUrl, Redirects, UrlKind};

pub const CACHE_TTL: Duration = Duration::from_secs(10 * 60);
pub const CACHE_MAX_ENTRIES: u64 = 10_000;
/// A short link always points to the same post, so remember it for long.
pub const SHORT_LINK_TTL: Duration = Duration::from_secs(24 * 60 * 60);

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

/// Short link (`vt.tiktok.com/…`) → where it leads, so pasting the same short
/// link again costs no request to TikTok/Facebook. Only successes are kept.
#[derive(Clone)]
pub struct ShortLinkCache {
    inner: Cache<String, NormalizedUrl>,
}

impl ShortLinkCache {
    pub fn new() -> Self {
        Self {
            inner: Cache::builder()
                .max_capacity(CACHE_MAX_ENTRIES)
                .time_to_live(SHORT_LINK_TTL)
                .build(),
        }
    }

    /// Like [`platform::expand`], with short-link expansions remembered.
    pub async fn expand(
        &self,
        link: NormalizedUrl,
        redirects: &impl Redirects,
    ) -> Result<NormalizedUrl, AppError> {
        if link.kind() != UrlKind::ShortLink {
            return Ok(link);
        }
        let key = link.as_str().to_string();
        self.inner
            .try_get_with(key, platform::expand(link, redirects))
            .await
            .map_err(|shared| (*shared).clone())
    }
}

impl Default for ShortLinkCache {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use url::Url;

    /// Always redirects to the same TikTok photo post, counting requests.
    #[derive(Default)]
    struct CountingRedirects {
        calls: AtomicUsize,
    }

    impl Redirects for CountingRedirects {
        async fn next_location(&self, _url: &Url) -> Result<Option<Url>, AppError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Ok(Some(
                Url::parse("https://www.tiktok.com/@u/photo/42?_r=1").unwrap(),
            ))
        }
    }

    #[tokio::test]
    async fn short_link_is_expanded_once() {
        let cache = ShortLinkCache::new();
        let redirects = CountingRedirects::default();
        for input in [
            "https://vt.tiktok.com/ZS1/",
            "https://vt.tiktok.com/ZS1/?x=1",
        ] {
            let link = platform::normalize(input).unwrap();
            let link = cache.expand(link, &redirects).await.unwrap();
            assert_eq!(link.as_str(), "https://www.tiktok.com/@u/photo/42");
        }
        assert_eq!(redirects.calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn normal_links_skip_the_cache() {
        let cache = ShortLinkCache::new();
        let redirects = CountingRedirects::default();
        let link = platform::normalize("https://www.tiktok.com/@u/video/1").unwrap();
        cache.expand(link, &redirects).await.unwrap();
        assert_eq!(redirects.calls.load(Ordering::SeqCst), 0);
    }
}
