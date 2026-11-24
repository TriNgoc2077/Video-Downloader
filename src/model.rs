//! What an extractor returns: a post with its media items and the download
//! options of each item (system-design §7).
//!
//! These types are produced in M3, put into download tokens in M4 (that is why
//! they can be serialized *and* deserialized) and sent to the browser in M5.

use serde::{Deserialize, Serialize};
use url::Url;

use crate::platform::Platform;

/// One post (a reel, a TikTok video, a carousel, a photo slideshow…).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaInfo {
    pub platform: Platform,
    /// The platform's own id for the post.
    pub id: String,
    /// Short text describing the post (also used for file names in M4).
    pub title: Option<String>,
    pub author: Option<String>,
    /// Seconds, when known.
    pub duration: Option<f64>,
    /// At least one item; a carousel has several.
    pub items: Vec<MediaItem>,
}

/// One downloadable thing inside a post: a video, a photo or a sound track.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaItem {
    /// Position in the post, starting at 0.
    pub index: usize,
    pub kind: MediaKind,
    pub thumbnail: Option<Remote>,
    /// Never empty. `formats[0]` is the recommended choice and always plays
    /// everywhere when such a format exists (h264 video, jpg/png photo, mp3).
    pub formats: Vec<Format>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    Video,
    Image,
    /// Background music of a TikTok photo slideshow.
    Audio,
}

/// One download option of an item, e.g. "720p" or "1080p (HD)".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Format {
    /// Short label for the button: "540p", "HD", "SD", "Ảnh gốc", "MP3".
    pub label: String,
    /// File extension without the dot: "mp4", "jpg", "mp3"…
    pub ext: String,
    /// The **short side** in pixels (1080 for a 1080×1920 vertical video), so
    /// "1080p" means the same thing for vertical and horizontal video.
    /// `None` when the platform does not say (Instagram/Facebook progressive).
    pub resolution: Option<u32>,
    /// Bytes, when known.
    pub filesize: Option<u64>,
    pub has_audio: bool,
    pub compat: Compat,
    pub source: Source,
}

/// Will this file play on every phone?
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Compat {
    /// h264 video, jpg/png photo, mp3/aac audio.
    Universal,
    /// h265 / VP9 / AV1: may not play on older iPhones or in the Photos app.
    Limited,
}

/// Where the bytes come from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// One file, streamed as is (supports resuming with `Range`).
    Direct(Remote),
    /// Separate video and audio, joined by ffmpeg while streaming (M6).
    Muxed { video: Remote, audio: Remote },
}

/// A file on a platform CDN plus the headers needed to fetch it again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Remote {
    pub url: Url,
    /// e.g. `Referer` and `Cookie` for TikTok video.
    pub headers: Vec<(String, String)>,
}
