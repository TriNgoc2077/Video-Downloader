//! Turning a link into a [`MediaInfo`] by running yt-dlp or gallery-dl.
//!
//! ```text
//! NormalizedUrl ──► Router ──► YtDlp ─────┐   (subprocess: process.rs)
//!                     │                   ├──► JSON ──► select.rs ──► MediaInfo
//!                     └──────► GalleryDl ─┘
//! ```
//!
//! The [`Router`] picks the tool from the platform and [`UrlKind`]
//! (system-design §4) and falls back from yt-dlp to gallery-dl for Facebook
//! posts.

pub mod fake;
pub mod gallerydl;
pub mod process;
pub mod select;
pub mod ytdlp;

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use crate::config::Config;
use crate::error::{AppError, ErrorCode};
use crate::model::MediaInfo;
use crate::platform::{NormalizedUrl, Platform, UrlKind};

use self::gallerydl::GalleryDl;
use self::process::{ProcessError, ProcessRunner};
use self::ytdlp::YtDlp;

/// Largest JSON we accept from a tool. A 29-photo TikTok slideshow is ~1 MB.
pub const MAX_TOOL_OUTPUT: usize = 20 * 1024 * 1024;

/// Anything that can turn a validated link into a [`MediaInfo`].
pub trait Extractor {
    fn extract(
        &self,
        url: &NormalizedUrl,
    ) -> impl Future<Output = Result<MediaInfo, ExtractError>> + Send;
}

/// A boxed, sendable future: what [`DynExtractor`] returns.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// [`Extractor`] in a form that can live behind `dyn` (in `AppState`).
///
/// `Extractor::extract` returns "some future type, different for each
/// extractor", which `dyn` cannot hold. This version puts the future in a
/// `Box`, so every extractor returns the *same* type. Never implement it by
/// hand: every `Extractor` gets it for free (blanket impl below).
pub trait DynExtractor: Send + Sync {
    fn extract_boxed<'a>(
        &'a self,
        url: &'a NormalizedUrl,
    ) -> BoxFuture<'a, Result<MediaInfo, ExtractError>>;
}

impl<E: Extractor + Send + Sync> DynExtractor for E {
    fn extract_boxed<'a>(
        &'a self,
        url: &'a NormalizedUrl,
    ) -> BoxFuture<'a, Result<MediaInfo, ExtractError>> {
        Box::pin(self.extract(url))
    }
}

/// The extractor as shared by all requests.
pub type SharedExtractor = Arc<dyn DynExtractor>;

/// Size limits applied while choosing formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub max_filesize_bytes: u64,
    pub max_duration_secs: u64,
}

impl Limits {
    pub fn from_config(config: &Config) -> Self {
        Self {
            max_filesize_bytes: config.max_filesize_mb * 1024 * 1024,
            max_duration_secs: config.max_duration_secs,
        }
    }
}

impl Default for Limits {
    fn default() -> Self {
        Self::from_config(&Config::default())
    }
}

/// Why an extraction failed. More detailed than [`ErrorCode`]: the router needs
/// to know whether trying the other tool makes sense.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtractErrorKind {
    /// The tool does not handle this kind of URL.
    Unsupported,
    /// The tool understood the URL but found nothing it can download.
    NoMedia,
    LoginRequired,
    NotFound,
    /// The platform refused us (403, 429, "IP blocked"…).
    Blocked,
    Timeout,
    TooLarge,
    /// Longer than the duration limit (3 minutes on YouTube, M30).
    TooLong,
    Other,
}

impl ExtractErrorKind {
    /// May another tool succeed where this one failed?
    ///
    /// `LoginRequired` too: Facebook sometimes shows yt-dlp a login wall
    /// ("only available for registered users") for a *public* post that
    /// gallery-dl can read (M9: 2 of ~10 runs on the same post).
    pub fn allows_fallback(self) -> bool {
        matches!(
            self,
            Self::Unsupported | Self::NoMedia | Self::LoginRequired
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{kind:?}: {detail}")]
pub struct ExtractError {
    pub kind: ExtractErrorKind,
    /// For logs only (tool output, parse errors…).
    pub detail: String,
}

impl ExtractError {
    pub fn new(kind: ExtractErrorKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
        }
    }

    /// Build an error from a tool's error text (stderr, or gallery-dl's error message).
    pub fn from_tool_output(text: &str) -> Self {
        Self::new(classify_message(text), last_lines(text, 3))
    }
}

impl From<ExtractError> for AppError {
    fn from(e: ExtractError) -> Self {
        let code = match e.kind {
            ExtractErrorKind::Unsupported => ErrorCode::UnsupportedPlatform,
            ExtractErrorKind::NoMedia | ExtractErrorKind::NotFound => ErrorCode::NotFound,
            ExtractErrorKind::LoginRequired => ErrorCode::PrivateOrLoginRequired,
            ExtractErrorKind::Blocked => ErrorCode::UpstreamBlocked,
            ExtractErrorKind::Timeout => ErrorCode::Timeout,
            ExtractErrorKind::TooLarge => ErrorCode::TooLarge,
            ExtractErrorKind::TooLong => ErrorCode::TooLong,
            ExtractErrorKind::Other => ErrorCode::Internal,
        };
        AppError::with_detail(code, e.detail)
    }
}

impl From<ProcessError> for ExtractError {
    fn from(e: ProcessError) -> Self {
        let kind = match e {
            ProcessError::Timeout(_) => ExtractErrorKind::Timeout,
            _ => ExtractErrorKind::Other,
        };
        Self::new(kind, e.to_string())
    }
}

/// Text patterns seen in real yt-dlp / gallery-dl errors (system-design §14),
/// checked **in this order** — the first group with a match wins.
/// Patterns are lowercase; the message is lowercased before matching.
const ERROR_PATTERNS: &[(ExtractErrorKind, &[&str])] = &[
    (
        ExtractErrorKind::Unsupported,
        &["unsupported url", "no suitable extractor"],
    ),
    (
        ExtractErrorKind::NoMedia,
        &[
            "cannot parse data",
            "no video formats found",
            "no media found",
            // yt-dlp on an X post with photos only (or only text): gallery-dl
            // gets the photos (yt_dlp/extractor/twitter.py, 2026.12.06).
            "no video could be found",
        ],
    ),
    (
        ExtractErrorKind::LoginRequired,
        &[
            "empty media response", // Instagram: private, deleted, or age-restricted
            "login required",
            "registered users", // yt-dlp FB: "only available for registered users"
            "log in",
            "logged-in",
            "logged in",
            "401 unauthorized",
            "private",
            // X (yt-dlp twitter.py): "NSFW tweet requires authentication",
            // "You are not authorized to view this protected tweet".
            "requires authentication",
            "not authorized to view",
        ],
    ),
    // HTTP codes are matched with their words ("error 403", "403 forbidden"),
    // never as bare numbers: post ids are long digit strings ("…1740308").
    // "Blocked" comes before "NotFound" because "503 service unavailable"
    // contains "unavailable".
    (
        ExtractErrorKind::Blocked,
        &[
            "ip address is blocked", // TikTok (also seen for a non-existent video id)
            // YouTube on a datacenter IP: "Sign in to confirm you’re not a bot".
            // Not "login required": the video is public, the server is refused.
            "sign in to confirm",
            "not a bot",
            // X: yt-dlp's "Could not retrieve guest token" (X refused a
            // logged-out visitor, e.g. from a datacenter IP). Not just
            // "guest token": gallery-dl always prints
            // "[twitter][info] Requesting guest token".
            "could not retrieve guest token",
            "error 403",
            "403 forbidden",
            "error 429",
            "429 too many",
            "too many requests",
            "rate-limit",
            "rate limit",
            "500 internal server error", // gallery-dl: "'500 Internal Server Error' for …"
            "502 bad gateway",
            "503 service unavailable",
            "error 500", // yt-dlp: "HTTP Error 503: Service Unavailable"
            "error 502",
            "error 503",
        ],
    ),
    (
        ExtractErrorKind::NotFound,
        &[
            "error 404",
            "404 not found",
            "not available",
            "unavailable",
            "does not exist",
            "not found",
            "has been removed",
            // X shows a "tombstone" for deleted posts / suspended accounts:
            // yt-dlp says "Twitter API says: This Post was deleted…".
            "twitter api says",
        ],
    ),
    (ExtractErrorKind::Timeout, &["timed out", "timeout"]),
];

/// Decide what kind of failure a tool's error text describes.
pub fn classify_message(text: &str) -> ExtractErrorKind {
    // Only look at the error lines when there are any: info lines such as
    // "[tiktok][info] Solving JavaScript challenge" must not influence the result.
    let lower = text.to_lowercase();
    let error_lines: Vec<&str> = lower.lines().filter(|l| l.contains("error")).collect();
    let haystack = if error_lines.is_empty() {
        lower.clone()
    } else {
        error_lines.join("\n")
    };

    ERROR_PATTERNS
        .iter()
        .find(|(_, patterns)| patterns.iter().any(|p| haystack.contains(p)))
        .map(|(kind, _)| *kind)
        .unwrap_or(ExtractErrorKind::Other)
}

fn last_lines(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

/// Which tool(s) to run for a link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    YtDlp,
    GalleryDl,
    /// yt-dlp first; gallery-dl if yt-dlp says "not for me" / "nothing here".
    YtDlpThenGalleryDl,
}

/// The routing table of system-design §4.
pub fn route(url: &NormalizedUrl) -> Route {
    match (url.platform(), url.kind()) {
        (Platform::TikTok, UrlKind::Photo) => Route::GalleryDl,
        (Platform::TikTok, UrlKind::Video) => Route::YtDlp,
        (Platform::TikTok, _) => Route::YtDlpThenGalleryDl,
        // gallery-dl gets 401 on Instagram; yt-dlp handles photos too.
        (Platform::Instagram, _) => Route::YtDlp,
        (Platform::Facebook, UrlKind::Video) => Route::YtDlp,
        (Platform::Facebook, _) => Route::YtDlpThenGalleryDl,
        (Platform::YouTube, _) => Route::YtDlp,
        // yt-dlp gives several sizes of a video; posts with photos only go to
        // gallery-dl (M31). A post with photos *and* a video: only the video.
        (Platform::X, _) => Route::YtDlpThenGalleryDl,
    }
}

/// Runs the right extractor for each link.
///
/// Generic over the two extractors so tests can plug in [`fake::FakeExtractor`].
pub struct Router<Y, G> {
    ytdlp: Y,
    gallerydl: G,
}

impl<Y, G> Router<Y, G> {
    pub fn new(ytdlp: Y, gallerydl: G) -> Self {
        Self { ytdlp, gallerydl }
    }
}

impl Router<YtDlp, GalleryDl> {
    /// The real router: both tools share one [`ProcessRunner`], so
    /// `EXTRACT_MAX_CONCURRENCY` limits yt-dlp and gallery-dl *together*.
    pub fn from_config(config: &Config) -> Self {
        let runner = Arc::new(ProcessRunner::new(
            config.extract_max_concurrency,
            config.extract_timeout,
            MAX_TOOL_OUTPUT,
        ));
        let limits = Limits::from_config(config);
        let proxy = config.extract_proxy_url.clone();
        Self::new(
            YtDlp::new(
                config.ytdlp_path.clone(),
                proxy.clone(),
                runner.clone(),
                limits,
            )
            .with_youtube_cookies(config.youtube_cookies_file.clone())
            .with_youtube_player_client(config.youtube_player_client.clone()),
            GalleryDl::new(config.gallerydl_path.clone(), proxy, runner, limits),
        )
    }
}

impl<Y, G> Extractor for Router<Y, G>
where
    Y: Extractor + Sync,
    G: Extractor + Sync,
{
    async fn extract(&self, url: &NormalizedUrl) -> Result<MediaInfo, ExtractError> {
        match route(url) {
            Route::YtDlp => self.ytdlp.extract(url).await,
            Route::GalleryDl => self.gallerydl.extract(url).await,
            Route::YtDlpThenGalleryDl => match self.ytdlp.extract(url).await {
                Err(e) if e.kind.allows_fallback() => {
                    // Never the link itself (privacy page): only what kind it was.
                    tracing::debug!(
                        platform = ?url.platform(),
                        kind = ?url.kind(),
                        error = %crate::error::log_safe(&e.to_string()),
                        "yt-dlp gave up, trying gallery-dl"
                    );
                    self.gallerydl.extract(url).await.map_err(|g| {
                        // A login wall from yt-dlp is the clearer reason.
                        if e.kind == ExtractErrorKind::LoginRequired {
                            e
                        } else if let Some(hidden) = x_hidden_media(&e, &g, url.platform()) {
                            hidden
                        } else {
                            after_failed_fallback(g, url.platform())
                        }
                    })
                }
                other => other,
            },
        }
    }
}

/// X shows a post marked "sensitive" to logged-out visitors without its
/// media: yt-dlp finds no video, gallery-dl calls the post "Unavailable"
/// (seen on Render, 2026-12-09). Only a login would show it. A post with
/// only text is different: gallery-dl then finds it but with no files
/// (`NoMedia`), and it stays `NotFound`.
fn x_hidden_media(
    ytdlp: &ExtractError,
    gallerydl: &ExtractError,
    platform: Platform,
) -> Option<ExtractError> {
    (platform == Platform::X
        && ytdlp.kind == ExtractErrorKind::NoMedia
        && gallerydl.kind == ExtractErrorKind::NotFound)
        .then(|| {
            ExtractError::new(
                ExtractErrorKind::LoginRequired,
                format!(
                    "X hides this post's media from logged-out visitors: {ytdlp} / {gallerydl}"
                ),
            )
        })
}

/// Both tools failed on a post (system-design §14): report `NotFound`,
/// except for failures that clearly say something else.
/// Facebook answers a deleted or mistyped post with "500 Internal Server
/// Error", which on its own would look like a block. X does not, so a block
/// stays a block there.
fn after_failed_fallback(e: ExtractError, platform: Platform) -> ExtractError {
    match e.kind {
        ExtractErrorKind::LoginRequired
        | ExtractErrorKind::Timeout
        | ExtractErrorKind::TooLarge => e,
        ExtractErrorKind::Blocked if platform == Platform::X => e,
        _ => ExtractError::new(
            ExtractErrorKind::NotFound,
            format!("both tools failed: {e}"),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extractor::fake::FakeExtractor;
    use crate::platform::normalize;
    use ExtractErrorKind::*;

    #[test]
    fn error_messages_from_real_runs() {
        let cases = [
            (
                "ERROR: No suitable extractor found for URL https://www.tiktok.com/@i_miss.h/photo/7665534225449241877",
                Unsupported,
            ),
            ("ERROR: Unsupported URL: https://example.com", Unsupported),
            (
                "ERROR: [facebook] 2125083911757174: Cannot parse data; please report this issue on  https://github.com/yt-dlp/yt-dlp/issues?q= , filling out the appropriate issue template.",
                NoMedia,
            ),
            (
                "ERROR: [facebook] 2125083911757174: This video is only available for registered users. Use --cookies-from-browser or --cookies for the authentication.",
                LoginRequired,
            ),
            (
                "ERROR: [Instagram] DdYNQ9sFoz0: No video formats found!; please report this issue",
                NoMedia,
            ),
            (
                "ERROR: [Instagram] AAAAAAAAAAA: Instagram sent an empty media response. Check if this post is accessible in your browser without being logged-in.",
                LoginRequired,
            ),
            (
                "'401 Unauthorized' for 'https://www.instagram.com/api/v1/media/3987996065068910312/info/'",
                LoginRequired,
            ),
            (
                "[tiktok][info] Solving JavaScript challenge\n[tiktok][error] https://www.tiktok.com/@nobody_x/video/7000000000000000001: Requested post not available",
                NotFound,
            ),
            (
                "ERROR: [TikTok] 123: Unable to download webpage: HTTP Error 404: Not Found",
                NotFound,
            ),
            (
                // Digits of the id must not look like an HTTP status.
                "ERROR: [TikTok] 7658861391901740308: Requested post not available",
                NotFound,
            ),
            (
                "ERROR: [facebook] 1: HTTP Error 503: Service Unavailable",
                Blocked,
            ),
            (
                "ERROR: [TikTok] 7000000000000000001: Your IP address is blocked from accessing this post",
                Blocked,
            ),
            (
                "ERROR: [TikTok] 7658861391901740308: Unable to download webpage: HTTP Error 403: Forbidden (caused by <HTTPError 403: Forbidden>)",
                Blocked,
            ),
            (
                "'500 Internal Server Error' for 'https://www.facebook.com/100027667585148/posts/1/'",
                Blocked,
            ),
            (
                "ERROR: [Instagram] x: HTTP Error 429: Too Many Requests",
                Blocked,
            ),
            (
                // YouTube on a datacenter IP (Render, 2026-12-09). The quote is a curly ’.
                "ERROR: [youtube] iUhKSn4tEgk: Sign in to confirm you’re not a bot. Use --cookies-from-browser or --cookies for the authentication.",
                Blocked,
            ),
            // X: messages from yt-dlp's twitter.py (not seen live yet, M31).
            (
                "ERROR: [twitter] 2130244242207645826: No video could be found in this tweet",
                NoMedia,
            ),
            (
                "ERROR: [twitter] 2130244242207645826: NSFW tweet requires authentication. Use --cookies-from-browser or --cookies for the authentication.",
                LoginRequired,
            ),
            (
                "ERROR: [twitter] 2130244242207645826: You are not authorized to view this protected tweet. Use --cookies-from-browser or --cookies for the authentication.",
                LoginRequired,
            ),
            (
                "ERROR: [twitter] 2130244242207645826: Twitter API says: This Post was deleted by the Post author",
                NotFound,
            ),
            (
                "ERROR: [twitter] 2130244242207645826: Could not retrieve guest token",
                Blocked,
            ),
            (
                // gallery-dl on a "sensitive" X post, logged out (Render).
                "'Unavailable'",
                NotFound,
            ),
            (
                // gallery-dl's normal progress line on every X post.
                "[twitter][info] Requesting guest token\n",
                Other,
            ),
            ("ERROR: [facebook] 1: Read timed out.", Timeout),
            ("ERROR: something nobody has seen before", Other),
            ("", Other),
        ];
        for (text, expected) in cases {
            assert_eq!(classify_message(text), expected, "for {text:?}");
        }
    }

    #[test]
    fn routing_table() {
        let cases = [
            ("https://www.tiktok.com/@u/video/1", Route::YtDlp),
            ("https://www.tiktok.com/@u/photo/1", Route::GalleryDl),
            ("https://www.tiktok.com/@u", Route::YtDlpThenGalleryDl),
            ("https://www.instagram.com/reel/A", Route::YtDlp),
            ("https://www.instagram.com/p/A", Route::YtDlp),
            ("https://www.facebook.com/reel/1", Route::YtDlp),
            (
                "https://www.facebook.com/u/posts/1",
                Route::YtDlpThenGalleryDl,
            ),
            (
                "https://www.facebook.com/photo?fbid=1",
                Route::YtDlpThenGalleryDl,
            ),
            ("https://x.com/u/status/1", Route::YtDlpThenGalleryDl),
        ];
        for (input, expected) in cases {
            assert_eq!(route(&normalize(input).unwrap()), expected, "for {input}");
        }
    }

    #[tokio::test]
    async fn facebook_post_falls_back_to_gallery_dl() {
        let router = Router::new(
            FakeExtractor::failing(NoMedia),
            FakeExtractor::ok(fake::sample_info(Platform::Facebook)),
        );
        let url = normalize("https://www.facebook.com/u/posts/1").unwrap();
        assert!(router.extract(&url).await.is_ok());
        assert_eq!(router.ytdlp.calls(), 1);
        assert_eq!(router.gallerydl.calls(), 1);
    }

    #[tokio::test]
    async fn both_tools_failing_on_a_facebook_post_is_not_found() {
        let router = Router::new(
            FakeExtractor::failing(NoMedia),
            FakeExtractor::failing(Blocked),
        );
        let url = normalize("https://www.facebook.com/u/posts/1").unwrap();
        assert_eq!(router.extract(&url).await.unwrap_err().kind, NotFound);

        let router = Router::new(
            FakeExtractor::failing(NoMedia),
            FakeExtractor::failing(LoginRequired),
        );
        assert_eq!(router.extract(&url).await.unwrap_err().kind, LoginRequired);
    }

    #[tokio::test]
    async fn login_wall_from_ytdlp_falls_back_to_gallery_dl() {
        // M9: yt-dlp sometimes gets a login wall for a public FB post.
        let router = Router::new(
            FakeExtractor::failing(LoginRequired),
            FakeExtractor::ok(fake::sample_info(Platform::Facebook)),
        );
        let url = normalize("https://www.facebook.com/u/posts/1").unwrap();
        assert!(router.extract(&url).await.is_ok());
        assert_eq!(router.gallerydl.calls(), 1);

        // Both fail: the login wall is the reason reported, not NOT_FOUND.
        let router = Router::new(
            FakeExtractor::failing(LoginRequired),
            FakeExtractor::failing(Blocked),
        );
        assert_eq!(router.extract(&url).await.unwrap_err().kind, LoginRequired);
    }

    #[tokio::test]
    async fn x_photo_post_falls_back_and_a_block_stays_a_block() {
        let url = normalize("https://x.com/u/status/1").unwrap();
        let router = Router::new(
            FakeExtractor::failing(NoMedia),
            FakeExtractor::ok(fake::sample_info(Platform::X)),
        );
        assert!(router.extract(&url).await.is_ok());
        assert_eq!(router.gallerydl.calls(), 1);

        let router = Router::new(
            FakeExtractor::failing(NoMedia),
            FakeExtractor::failing(Blocked),
        );
        assert_eq!(router.extract(&url).await.unwrap_err().kind, Blocked);

        // A post with only text (or a link): nothing from either tool.
        let router = Router::new(
            FakeExtractor::failing(NoMedia),
            FakeExtractor::failing(NoMedia),
        );
        assert_eq!(router.extract(&url).await.unwrap_err().kind, NotFound);

        // A "sensitive" post seen logged out (Render, 2026-12-09): yt-dlp
        // finds no video, gallery-dl says 'Unavailable' → needs a login.
        let router = Router::new(
            FakeExtractor::failing(NoMedia),
            FakeExtractor::failing(NotFound),
        );
        assert_eq!(router.extract(&url).await.unwrap_err().kind, LoginRequired);

        // On Facebook the same pair is still NOT_FOUND.
        let fb = normalize("https://www.facebook.com/u/posts/1").unwrap();
        assert_eq!(router.extract(&fb).await.unwrap_err().kind, NotFound);
    }

    #[tokio::test]
    async fn login_wall_on_a_facebook_video_has_no_fallback() {
        let router = Router::new(
            FakeExtractor::failing(LoginRequired),
            FakeExtractor::ok(fake::sample_info(Platform::Facebook)),
        );
        let url = normalize("https://www.facebook.com/reel/1").unwrap();
        assert_eq!(router.extract(&url).await.unwrap_err().kind, LoginRequired);
        assert_eq!(router.gallerydl.calls(), 0);
    }

    #[tokio::test]
    async fn tiktok_photo_goes_straight_to_gallery_dl() {
        let router = Router::new(
            FakeExtractor::failing(Other),
            FakeExtractor::ok(fake::sample_info(Platform::TikTok)),
        );
        let url = normalize("https://www.tiktok.com/@u/photo/1").unwrap();
        assert!(router.extract(&url).await.is_ok());
        assert_eq!(router.ytdlp.calls(), 0);
    }

    #[test]
    fn extract_errors_map_to_api_codes() {
        let code = |kind| AppError::from(ExtractError::new(kind, "")).code;
        assert_eq!(code(LoginRequired), ErrorCode::PrivateOrLoginRequired);
        assert_eq!(code(NoMedia), ErrorCode::NotFound);
        assert_eq!(code(Blocked), ErrorCode::UpstreamBlocked);
        assert_eq!(code(Unsupported), ErrorCode::UnsupportedPlatform);
    }
}
