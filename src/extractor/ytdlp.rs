//! yt-dlp: videos on every platform, and Instagram photos.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use serde::Deserialize;

use super::process::{ProcessRunner, args};
use super::{ExtractError, ExtractErrorKind, Extractor, Limits, select};
use crate::model::MediaInfo;
use crate::platform::{NormalizedUrl, Platform};

/// Only these yt-dlp extractors may run. In particular the "generic"
/// extractor (which downloads from any website) is off — anti-SSRF.
pub const ALLOWED_EXTRACTORS: &str =
    "Instagram,instagram:story,facebook,facebook:reel,FacebookRedirectURL,TikTok,vm.tiktok,youtube";

pub struct YtDlp {
    program: PathBuf,
    proxy: Option<String>,
    runner: Arc<ProcessRunner>,
    limits: Limits,
}

impl YtDlp {
    pub fn new(
        program: PathBuf,
        proxy: Option<String>,
        runner: Arc<ProcessRunner>,
        limits: Limits,
    ) -> Self {
        Self {
            program,
            proxy,
            runner,
            limits,
        }
    }
}

/// The exact command line (system-design §4).
pub fn command_args(url: &NormalizedUrl, proxy: Option<&str>) -> Vec<String> {
    let mut list = args([
        "--ignore-config", // ignore any yt-dlp config file on the machine
        "--no-cache-dir",
        "-J", // print everything as one JSON document, download nothing
        "--no-warnings",
        "--use-extractors",
        ALLOWED_EXTRACTORS,
        "--socket-timeout",
        "10",
    ]);
    if url.platform() == Platform::Instagram {
        // Photo posts have no video: without this flag yt-dlp fails with
        // "No video formats found" instead of returning the photos.
        list.push("--ignore-no-formats-error".into());
    }
    if let Some(proxy) = proxy {
        list.extend(args(["--proxy", proxy]));
    }
    // "--" = "options end here": the URL can never be read as an option.
    list.extend(args(["--", url.as_str()]));
    list
}

impl Extractor for YtDlp {
    async fn extract(&self, url: &NormalizedUrl) -> Result<MediaInfo, ExtractError> {
        let output = self
            .runner
            .run(&self.program, &command_args(url, self.proxy.as_deref()))
            .await?;
        if !output.success() {
            return Err(ExtractError::from_tool_output(&output.stderr));
        }
        parse(&output.stdout, url.platform(), &self.limits)
    }
}

/// Parse yt-dlp's `-J` output and choose the formats to offer.
pub fn parse(json: &[u8], platform: Platform, limits: &Limits) -> Result<MediaInfo, ExtractError> {
    let raw: RawInfo = serde_json::from_slice(json)
        .map_err(|e| ExtractError::new(ExtractErrorKind::Other, format!("bad yt-dlp JSON: {e}")))?;
    select::from_ytdlp(raw, platform, limits)
}

// ---------------------------------------------------------------------------
// The parts of yt-dlp's JSON we read. Every field is optional (`Option` or
// `#[serde(default)]`): yt-dlp output differs between platforms and versions,
// and a missing field must not break parsing. Unknown fields are ignored.
// ---------------------------------------------------------------------------

/// A video, or (when `entries` is not empty) a playlist such as a carousel.
#[derive(Debug, Default, Deserialize)]
pub struct RawInfo {
    #[serde(rename = "_type")]
    pub kind: Option<String>,
    pub id: Option<String>,
    pub title: Option<String>,
    pub description: Option<String>,
    pub uploader: Option<String>,
    pub channel: Option<String>,
    pub duration: Option<f64>,
    pub thumbnail: Option<String>,
    #[serde(default)]
    pub thumbnails: Vec<RawThumbnail>,
    #[serde(default)]
    pub formats: Vec<RawFormat>,
    #[serde(default)]
    pub entries: Vec<RawInfo>,
    #[serde(default)]
    pub http_headers: HashMap<String, String>,
    pub cookies: Option<String>,
}

#[derive(Debug, Default, Clone, Deserialize)]
pub struct RawFormat {
    pub format_id: Option<String>,
    pub ext: Option<String>,
    /// `"none"` = no video track; `None` (JSON null) = unknown.
    pub vcodec: Option<String>,
    /// `"none"` = no audio track; `None` (JSON null) = unknown.
    pub acodec: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub filesize: Option<f64>,
    pub filesize_approx: Option<f64>,
    /// Total bitrate in kbit/s.
    pub tbr: Option<f64>,
    pub protocol: Option<String>,
    pub format_note: Option<String>,
    /// Higher = preferred sound track. YouTube: 10 for the original
    /// language, -1 for its AI-dubbed copies (M30).
    pub language_preference: Option<i64>,
    pub url: Option<String>,
    #[serde(default)]
    pub http_headers: HashMap<String, String>,
    pub cookies: Option<String>,
}

#[derive(Debug, Default, Clone, Deserialize)]
pub struct RawThumbnail {
    pub url: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::normalize;

    #[test]
    fn command_line_for_instagram() {
        let url = normalize("https://www.instagram.com/p/ABC/").unwrap();
        let list = command_args(&url, None);
        assert!(list.contains(&"--ignore-no-formats-error".to_string()));
        assert_eq!(
            list[list.len() - 2..],
            ["--", "https://www.instagram.com/p/ABC"]
        );
    }

    #[test]
    fn command_line_for_tiktok_with_proxy() {
        let url = normalize("https://www.tiktok.com/@u/video/1").unwrap();
        let list = command_args(&url, Some("http://proxy:3128"));
        assert!(!list.contains(&"--ignore-no-formats-error".to_string()));
        let at = list.iter().position(|a| a == "--proxy").unwrap();
        assert_eq!(list[at + 1], "http://proxy:3128");
        assert_eq!(list.last().unwrap(), "https://www.tiktok.com/@u/video/1");
    }
}
