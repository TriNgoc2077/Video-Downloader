//! A stand-in extractor for tests: returns a fixed answer, counts calls and
//! can pretend to be slow. Public (not `#[cfg(test)]`) because the API tests in
//! `tests/` (M5) use it too.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use url::Url;

use super::{ExtractError, ExtractErrorKind, Extractor};
use crate::model::{Compat, Format, MediaInfo, MediaItem, MediaKind, Remote, Source};
use crate::platform::{NormalizedUrl, Platform};

pub struct FakeExtractor {
    answer: Result<MediaInfo, ExtractError>,
    delay: Duration,
    calls: AtomicUsize,
}

impl FakeExtractor {
    /// Always succeeds with `info`.
    pub fn ok(info: MediaInfo) -> Self {
        Self::new(Ok(info))
    }

    /// Always fails with `kind`.
    pub fn failing(kind: ExtractErrorKind) -> Self {
        Self::new(Err(ExtractError::new(kind, "fake failure")))
    }

    /// Fails with `kind` and this tool output (log tests: it may quote the link).
    pub fn failing_with(kind: ExtractErrorKind, detail: &str) -> Self {
        Self::new(Err(ExtractError::new(kind, detail)))
    }

    fn new(answer: Result<MediaInfo, ExtractError>) -> Self {
        Self {
            answer,
            delay: Duration::ZERO,
            calls: AtomicUsize::new(0),
        }
    }

    /// Wait this long before answering (to test concurrent requests).
    pub fn with_delay(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    /// How many times `extract` was called.
    pub fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl Extractor for FakeExtractor {
    async fn extract(&self, _url: &NormalizedUrl) -> Result<MediaInfo, ExtractError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if !self.delay.is_zero() {
            tokio::time::sleep(self.delay).await;
        }
        self.answer.clone()
    }
}

/// A small one-video post, for tests that need *some* `MediaInfo`.
pub fn sample_info(platform: Platform) -> MediaInfo {
    let remote = |path: &str| Remote {
        url: Url::parse(&format!("https://cdn.example/{path}")).expect("valid URL"),
        headers: Vec::new(),
    };
    MediaInfo {
        platform,
        id: "sample".to_string(),
        title: Some("Sample video".to_string()),
        author: Some("sample_author".to_string()),
        duration: Some(5.0),
        items: vec![MediaItem {
            index: 0,
            kind: MediaKind::Video,
            thumbnail: Some(remote("thumb.jpg")),
            formats: vec![Format {
                label: "720p".to_string(),
                ext: "mp4".to_string(),
                resolution: Some(720),
                filesize: Some(1_000_000),
                has_audio: true,
                compat: Compat::Universal,
                source: Source::Direct(remote("video.mp4")),
            }],
        }],
    }
}
