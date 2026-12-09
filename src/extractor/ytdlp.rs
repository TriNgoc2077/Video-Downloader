//! yt-dlp: videos on every platform, and Instagram photos.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::Deserialize;

use super::process::{ProcessRunner, args};
use super::{ExtractError, ExtractErrorKind, Extractor, Limits, select};
use crate::model::MediaInfo;
use crate::platform::{NormalizedUrl, Platform};

/// Only these yt-dlp extractors may run. In particular the "generic"
/// extractor (which downloads from any website) is off — anti-SSRF.
pub const ALLOWED_EXTRACTORS: &str =
    "Instagram,instagram:story,facebook,facebook:reel,FacebookRedirectURL,TikTok,vm.tiktok,youtube";

/// X links get only X's extractor: a post with no video but a link makes
/// yt-dlp follow the link, and it must not land on YouTube / TikTok… (M31).
pub const X_EXTRACTORS: &str = "twitter";

pub struct YtDlp {
    program: PathBuf,
    proxy: Option<String>,
    runner: Arc<ProcessRunner>,
    limits: Limits,
    /// `YOUTUBE_COOKIES_FILE`: a spare account's cookies, YouTube links only.
    youtube_cookies: Option<PathBuf>,
    /// `YOUTUBE_PLAYER_CLIENT`, already checked by the config.
    youtube_player_client: Option<String>,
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
            youtube_cookies: None,
            youtube_player_client: None,
        }
    }

    /// Send these cookies to YouTube (and only YouTube). `None` = no cookies.
    pub fn with_youtube_cookies(mut self, file: Option<PathBuf>) -> Self {
        self.youtube_cookies = file;
        self
    }

    /// Ask yt-dlp for these YouTube clients (`visionos`…). `None` = its default.
    pub fn with_youtube_player_client(mut self, client: Option<String>) -> Self {
        self.youtube_player_client = client;
        self
    }
}

/// yt-dlp's cache for YouTube (player JavaScript, solved challenges).
pub fn youtube_cache_dir() -> PathBuf {
    std::env::temp_dir().join("pastego-ytdlp-cache")
}

/// Should this link's extraction carry the cookies file?
pub fn uses_cookies(url: &NormalizedUrl) -> bool {
    url.platform() == Platform::YouTube
}

/// Settings that change yt-dlp's command line, besides the link.
#[derive(Debug, Default, Clone, Copy)]
pub struct RunOptions<'a> {
    pub proxy: Option<&'a str>,
    /// Only passed for YouTube links (see [`uses_cookies`]).
    pub cookies: Option<&'a Path>,
    /// Only used for YouTube links.
    pub youtube_player_client: Option<&'a str>,
    /// Only used for X links: yt-dlp's `twitter:api` (`syndication`).
    pub x_api: Option<&'a str>,
}

/// X's endpoint for posts embedded in other websites. Tried when the normal
/// one shows no video (M31: X hides the video of a post marked "sensitive"
/// from logged-out visitors; this endpoint may still list it).
pub const X_RETRY_API: &str = "syndication";

/// The exact command line (system-design §4).
pub fn command_args(url: &NormalizedUrl, opts: RunOptions<'_>) -> Vec<String> {
    let mut list = args(["--ignore-config"]); // ignore any yt-dlp config file on the machine
    if url.platform() == Platform::YouTube {
        // YouTube: keep the player JavaScript and its solved challenges
        // between runs. Without it every link downloads and solves them again,
        // 20–45 s on Render's free CPU (2026-12-09). The cookies file is
        // not stored there (it stays in its own per-run copy).
        list.push("--cache-dir".into());
        list.push(youtube_cache_dir().to_string_lossy().into_owned());
    } else {
        list.push("--no-cache-dir".into());
    }
    list.extend(args([
        "-J", // print everything as one JSON document, download nothing
        "--no-warnings",
        "--use-extractors",
        if url.platform() == Platform::X {
            X_EXTRACTORS
        } else {
            ALLOWED_EXTRACTORS
        },
        "--socket-timeout",
        "10",
    ]));
    if url.platform() == Platform::Instagram {
        // Photo posts have no video: without this flag yt-dlp fails with
        // "No video formats found" instead of returning the photos.
        list.push("--ignore-no-formats-error".into());
    }
    if let Some(proxy) = opts.proxy {
        list.extend(args(["--proxy", proxy]));
    }
    if let (Platform::YouTube, Some(client)) = (url.platform(), opts.youtube_player_client) {
        list.push("--extractor-args".into());
        list.push(format!("youtube:player_client={client}"));
    }
    if let (Platform::X, Some(api)) = (url.platform(), opts.x_api) {
        list.push("--extractor-args".into());
        list.push(format!("twitter:api={api}"));
    }
    if let Some(cookies) = opts.cookies {
        list.push("--cookies".into());
        list.push(cookies.to_string_lossy().into_owned());
    }
    // "--" = "options end here": the URL can never be read as an option.
    list.extend(args(["--", url.as_str()]));
    list
}

impl Extractor for YtDlp {
    async fn extract(&self, url: &NormalizedUrl) -> Result<MediaInfo, ExtractError> {
        // yt-dlp writes the cookie jar back when it ends, and the original may
        // be read-only (a Render secret file) or used by another run at the
        // same time: every run gets its own private copy, deleted afterwards.
        let first = self.run_once(url, None).await;
        match first {
            Err(e) if url.platform() == Platform::X && e.kind == ExtractErrorKind::NoMedia => {
                // Only a success replaces the first answer: "no video" stays
                // the reason when the other endpoint fails too.
                match self.run_once(url, Some(X_RETRY_API)).await {
                    Ok(info) => {
                        tracing::debug!("X: video found through the {X_RETRY_API} endpoint");
                        Ok(info)
                    }
                    Err(retry) => {
                        tracing::debug!(
                            error = %crate::error::log_safe(&retry.to_string()),
                            "X: {X_RETRY_API} endpoint failed too"
                        );
                        Err(e)
                    }
                }
            }
            other => other,
        }
    }
}

impl YtDlp {
    async fn run_once(
        &self,
        url: &NormalizedUrl,
        x_api: Option<&str>,
    ) -> Result<MediaInfo, ExtractError> {
        let cookies = match &self.youtube_cookies {
            Some(file) if uses_cookies(url) => Some(CookieCopy::create(file).await?),
            _ => None,
        };
        let output = self
            .runner
            .run(
                &self.program,
                &command_args(
                    url,
                    RunOptions {
                        proxy: self.proxy.as_deref(),
                        cookies: cookies.as_ref().map(CookieCopy::path),
                        youtube_player_client: self.youtube_player_client.as_deref(),
                        x_api,
                    },
                ),
            )
            .await?;
        drop(cookies);
        if !output.success() {
            return Err(ExtractError::from_tool_output(&output.stderr));
        }
        parse(&output.stdout, url.platform(), &self.limits)
    }
}

/// A private (0600) copy of the cookies file in the temp folder, deleted on drop.
#[derive(Debug)]
pub struct CookieCopy {
    path: PathBuf,
}

impl CookieCopy {
    pub async fn create(source: &Path) -> Result<Self, ExtractError> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        // The file content is never put in an error: it is a secret.
        let fail = |what: &str, e: std::io::Error| {
            ExtractError::new(
                ExtractErrorKind::Other,
                format!("YOUTUBE_COOKIES_FILE: cannot {what}: {e}"),
            )
        };
        let content = tokio::fs::read(source).await.map_err(|e| fail("read", e))?;
        let path = std::env::temp_dir().join(format!(
            "pastego-cookies-{}-{}.txt",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let copy = Self { path };
        let mut file = tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&copy.path)
            .await
            .map_err(|e| fail("create the copy", e))?;
        // tokio writes in the background: flush, or yt-dlp may read an empty file.
        use tokio::io::AsyncWriteExt;
        file.write_all(&content)
            .await
            .map_err(|e| fail("write the copy", e))?;
        file.flush().await.map_err(|e| fail("write the copy", e))?;
        Ok(copy)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for CookieCopy {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// yt-dlp's `extractor_key` for X posts.
const X_EXTRACTOR_KEY: &str = "Twitter";

/// Parse yt-dlp's `-J` output and choose the formats to offer.
pub fn parse(json: &[u8], platform: Platform, limits: &Limits) -> Result<MediaInfo, ExtractError> {
    let raw: RawInfo = serde_json::from_slice(json)
        .map_err(|e| ExtractError::new(ExtractErrorKind::Other, format!("bad yt-dlp JSON: {e}")))?;
    // An X post with no video but a link to another site makes yt-dlp follow
    // that link (a YouTube video in a tweet comes back as YouTube, without
    // the 3-minute limit). Only the post's own media counts.
    if platform == Platform::X
        && let Some(key) = raw.extractor_key.as_deref()
        && key != X_EXTRACTOR_KEY
    {
        return Err(ExtractError::new(
            ExtractErrorKind::Unsupported,
            format!("X post links to another site ({key})"),
        ));
    }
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
    /// X: the post id (`id` is the video's own id there).
    pub display_id: Option<String>,
    /// Which yt-dlp extractor made this (`"Twitter"`, `"Youtube"`…).
    pub extractor_key: Option<String>,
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
        let list = command_args(&url, RunOptions::default());
        assert!(list.contains(&"--ignore-no-formats-error".to_string()));
        assert_eq!(
            list[list.len() - 2..],
            ["--", "https://www.instagram.com/p/ABC"]
        );
    }

    #[test]
    fn x_api_only_for_x() {
        let opts = RunOptions {
            x_api: Some(X_RETRY_API),
            ..Default::default()
        };
        let x = normalize("https://x.com/u/status/1").unwrap();
        let list = command_args(&x, opts);
        let at = list.iter().position(|a| a == "--extractor-args").unwrap();
        assert_eq!(list[at + 1], "twitter:api=syndication");
        assert!(at < list.iter().position(|a| a == "--").unwrap());
        let tt = normalize("https://www.tiktok.com/@u/video/1").unwrap();
        assert!(!command_args(&tt, opts).contains(&"--extractor-args".to_string()));
    }

    #[test]
    fn x_links_get_only_the_x_extractor() {
        let extractors = |input| {
            let list = command_args(&normalize(input).unwrap(), RunOptions::default());
            let at = list.iter().position(|a| a == "--use-extractors").unwrap();
            list[at + 1].clone()
        };
        assert_eq!(extractors("https://x.com/u/status/1"), "twitter");
        assert_eq!(
            extractors("https://www.tiktok.com/@u/video/1"),
            ALLOWED_EXTRACTORS
        );
    }

    #[test]
    fn command_line_for_tiktok_with_proxy() {
        let url = normalize("https://www.tiktok.com/@u/video/1").unwrap();
        let list = command_args(
            &url,
            RunOptions {
                proxy: Some("http://proxy:3128"),
                ..Default::default()
            },
        );
        assert!(!list.contains(&"--ignore-no-formats-error".to_string()));
        let at = list.iter().position(|a| a == "--proxy").unwrap();
        assert_eq!(list[at + 1], "http://proxy:3128");
        assert_eq!(list.last().unwrap(), "https://www.tiktok.com/@u/video/1");
    }

    #[test]
    fn cookies_go_before_the_url() {
        let url = normalize("https://youtube.com/shorts/iUhKSn4tEgk").unwrap();
        let list = command_args(
            &url,
            RunOptions {
                cookies: Some(Path::new("/tmp/c.txt")),
                ..Default::default()
            },
        );
        let at = list.iter().position(|a| a == "--cookies").unwrap();
        assert_eq!(list[at + 1], "/tmp/c.txt");
        assert!(at < list.iter().position(|a| a == "--").unwrap());
    }

    #[test]
    fn only_youtube_keeps_a_cache() {
        let yt = normalize("https://youtube.com/shorts/iUhKSn4tEgk").unwrap();
        let list = command_args(&yt, RunOptions::default());
        assert!(!list.contains(&"--no-cache-dir".to_string()));
        let at = list.iter().position(|a| a == "--cache-dir").unwrap();
        assert_eq!(list[at + 1], youtube_cache_dir().to_string_lossy());

        let tt = normalize("https://www.tiktok.com/@u/video/1").unwrap();
        let list = command_args(&tt, RunOptions::default());
        assert!(list.contains(&"--no-cache-dir".to_string()));
        assert!(!list.contains(&"--cache-dir".to_string()));
    }

    #[test]
    fn player_client_only_for_youtube() {
        let opts = RunOptions {
            youtube_player_client: Some("visionos"),
            ..Default::default()
        };
        let yt = normalize("https://youtube.com/shorts/iUhKSn4tEgk").unwrap();
        let list = command_args(&yt, opts);
        let at = list.iter().position(|a| a == "--extractor-args").unwrap();
        assert_eq!(list[at + 1], "youtube:player_client=visionos");
        assert!(at < list.iter().position(|a| a == "--").unwrap());

        let tt = normalize("https://www.tiktok.com/@u/video/1").unwrap();
        assert!(!command_args(&tt, opts).contains(&"--extractor-args".to_string()));
    }

    #[test]
    fn cookies_only_for_youtube() {
        let yt = normalize("https://youtu.be/iUhKSn4tEgk").unwrap();
        let tt = normalize("https://www.tiktok.com/@u/video/1").unwrap();
        assert!(uses_cookies(&yt));
        assert!(!uses_cookies(&tt));
    }

    #[tokio::test]
    async fn cookie_copy_is_private_and_removed() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("pg-cookie-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("src.txt");
        std::fs::write(&src, "# Netscape HTTP Cookie File\n").unwrap();

        let copy = CookieCopy::create(&src).await.unwrap();
        let path = copy.path().to_path_buf();
        assert_ne!(path, src);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "# Netscape HTTP Cookie File\n"
        );
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        drop(copy);
        assert!(!path.exists(), "the copy is deleted after the run");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn missing_cookie_file_is_an_error() {
        let err = CookieCopy::create(Path::new("/nonexistent/cookies.txt"))
            .await
            .unwrap_err();
        assert!(
            err.detail.contains("YOUTUBE_COOKIES_FILE"),
            "{}",
            err.detail
        );
    }
}
