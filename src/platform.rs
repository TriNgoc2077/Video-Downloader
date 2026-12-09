//! Recognise, validate and clean up the link a user pasted.
//!
//! Two steps:
//!
//! 1. [`normalize`] — pure, no network: parse the text, check the host against a
//!    fixed whitelist, upgrade to `https`, drop tracking parameters, pick one
//!    canonical host per platform and classify the link ([`UrlKind`]).
//! 2. [`expand`] — open short links (`vt.tiktok.com/…`, `fb.watch/…`,
//!    `facebook.com/share/…`) one redirect at a time. **Every hop is checked
//!    against the whitelist before we connect to it**, so a short link can never
//!    make the server fetch an arbitrary address (SSRF).
//!
//! [`resolve`] runs both. The result, [`NormalizedUrl`], is what the extractor
//! (M3) receives and what the cache (M5) uses as its key.

use std::fmt;
use std::future::Future;
use std::time::Duration;

use reqwest::header::{HeaderMap, HeaderName, HeaderValue, LOCATION};
use reqwest::redirect::Policy;
use serde::{Deserialize, Serialize};
use url::{Host, Url};

use crate::error::{AppError, ErrorCode};

/// Longest input we accept. Real share links are < 300 characters.
pub const MAX_INPUT_LEN: usize = 2048;

/// Longest pasted text we look through for a link (a whole message with a
/// caption). Anything after this many bytes is ignored: links come early.
pub const MAX_MESSAGE_LEN: usize = 12 * 1024;

/// Maximum number of redirects followed when opening a short link.
pub const MAX_REDIRECTS: usize = 5;

/// Time limit for each redirect request.
pub const REDIRECT_TIMEOUT: Duration = Duration::from_secs(5);

/// Sent when opening short links; some platforms answer differently to unknown clients.
pub(crate) const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
                          (KHTML, like Gecko) Chrome/130.0 Safari/537.36";

/// The `Sec-Fetch-*` headers a browser sends when the user opens a link
/// (a top-level navigation typed or pasted into the address bar).
///
/// Facebook answers `400` to a browser `User-Agent` without them, on
/// `facebook.com/share/…` and `fb.watch` alike (2026-11-30). A real browser
/// always sends them, so the mismatch looks like a bot. TikTok does not care.
const NAVIGATION_HEADERS: [(&str, &str); 3] = [
    ("sec-fetch-mode", "navigate"),
    ("sec-fetch-dest", "document"),
    ("sec-fetch-site", "none"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Instagram,
    Facebook,
    TikTok,
    /// Short videos only (≤ 3 minutes, M30).
    YouTube,
    /// X (Twitter): one post's videos and photos (M31).
    X,
}

/// What a link points to, guessed from its path. Used to choose an extractor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UrlKind {
    Video,
    Photo,
    /// May hold video, photos, or both (Instagram `/p/`, Facebook posts).
    Post,
    /// Must be opened with [`expand`] first. Never returned by [`resolve`].
    ShortLink,
    /// Allowed host but unknown path — the extractor gets to try anyway.
    Unknown,
}

/// Every host we accept, exactly as written (no wildcard subdomains).
///
/// Notably absent: `l.facebook.com` / `lm.facebook.com` — Facebook's link
/// shims redirect to *any* external site.
const ALLOWED_HOSTS: &[(&str, Platform)] = &[
    ("instagram.com", Platform::Instagram),
    ("www.instagram.com", Platform::Instagram),
    ("m.instagram.com", Platform::Instagram),
    ("instagr.am", Platform::Instagram),
    ("www.instagr.am", Platform::Instagram),
    ("facebook.com", Platform::Facebook),
    ("www.facebook.com", Platform::Facebook),
    ("m.facebook.com", Platform::Facebook),
    ("web.facebook.com", Platform::Facebook),
    ("mbasic.facebook.com", Platform::Facebook),
    ("mobile.facebook.com", Platform::Facebook),
    ("touch.facebook.com", Platform::Facebook),
    ("fb.com", Platform::Facebook),
    ("www.fb.com", Platform::Facebook),
    ("fb.watch", Platform::Facebook),
    ("tiktok.com", Platform::TikTok),
    ("www.tiktok.com", Platform::TikTok),
    ("m.tiktok.com", Platform::TikTok),
    ("vt.tiktok.com", Platform::TikTok),
    ("vm.tiktok.com", Platform::TikTok),
    ("youtube.com", Platform::YouTube),
    ("www.youtube.com", Platform::YouTube),
    ("m.youtube.com", Platform::YouTube),
    ("youtu.be", Platform::YouTube),
    ("x.com", Platform::X),
    ("www.x.com", Platform::X),
    ("mobile.x.com", Platform::X),
    ("twitter.com", Platform::X),
    ("www.twitter.com", Platform::X),
    ("mobile.twitter.com", Platform::X),
];

/// Query parameters worth keeping; everything else (`igsh`, `_r`, `_t`,
/// `mibextid`, `is_from_webapp`, `utm_*`…) is tracking and gets removed.
/// Instagram and TikTok identify content by path alone, so they keep nothing.
const FACEBOOK_KEPT_PARAMS: &[&str] = &["v", "story_fbid", "id", "fbid"];

/// A link that passed every check. The fields are private, so the only way to
/// get one is through [`normalize`] / [`resolve`] — holding a `NormalizedUrl`
/// *proves* the URL was validated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NormalizedUrl {
    url: Url,
    platform: Platform,
    kind: UrlKind,
}

impl NormalizedUrl {
    pub fn url(&self) -> &Url {
        &self.url
    }

    pub fn as_str(&self) -> &str {
        self.url.as_str()
    }

    pub fn platform(&self) -> Platform {
        self.platform
    }

    pub fn kind(&self) -> UrlKind {
        self.kind
    }
}

impl fmt::Display for NormalizedUrl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.url.as_str())
    }
}

/// Validate and clean up a pasted link, without any network access.
pub fn normalize(input: &str) -> Result<NormalizedUrl, AppError> {
    let input = input.trim();
    if input.is_empty() || input.len() > MAX_INPUT_LEN {
        return Err(invalid(format!(
            "empty or too long ({} bytes)",
            input.len()
        )));
    }
    let url = match Url::parse(input) {
        Ok(url) => url,
        // "tiktok.com/@u/video/1" has no scheme: assume https.
        Err(url::ParseError::RelativeUrlWithoutBase) => Url::parse(&format!("https://{input}"))
            .map_err(|e| invalid(format!("{input:?}: {e}")))?,
        Err(e) => return Err(invalid(format!("{input:?}: {e}"))),
    };
    normalize_url(url)
}

/// Find the link in what the user pasted: a bare link **or a whole message**
/// such as `xem này https://vt.tiktok.com/ZS…/ hài quá 😂`.
///
/// Returns the first link in the text that passes [`normalize`] (so links to
/// other sites are skipped, even when they come first). When nothing is
/// found:
/// - the text was a single "word" → the error [`normalize`] gives for it
///   (same answers as before this function existed: `UNSUPPORTED_PLATFORM`
///   for a YouTube link, `INVALID_URL` for garbage);
/// - otherwise → `NO_LINK_FOUND`.
///
/// Pure: no network. Short links come back unopened (see [`expand`]).
pub fn extract_url(text: &str) -> Result<NormalizedUrl, AppError> {
    let text = prefix_at_char_boundary(text.trim(), MAX_MESSAGE_LEN);
    if let Some(link) = url_candidates(text).find_map(|c| normalize(c).ok()) {
        return Ok(link);
    }
    if text.contains(char::is_whitespace) {
        Err(AppError::with_detail(
            ErrorCode::NoLinkFound,
            format!("no supported link in {} bytes of text", text.len()),
        ))
    } else {
        normalize(text)
    }
}

/// Characters that may appear in a URL (RFC 3986). Anything else — spaces,
/// Vietnamese letters, emoji — ends a candidate.
fn is_url_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || "-._~:/?#[]@!$&'()*+,;=%".contains(c)
}

/// Pieces of `text` that could be a link, in order.
fn url_candidates(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !is_url_char(c)).filter_map(|run| {
        // "link:https://…" or "xemhttps://…": start at the scheme.
        let run = match scheme_start(run) {
            Some(i) => &run[i..],
            None => run,
        };
        let run = trim_punctuation(run);
        // A host needs a dot; skips most plain words cheaply.
        run.contains('.').then_some(run)
    })
}

/// Byte index of the first `http://` / `https://` (any letter case).
fn scheme_start(run: &str) -> Option<usize> {
    let lower = run.to_ascii_lowercase();
    ["https://", "http://"]
        .iter()
        .filter_map(|scheme| lower.find(scheme))
        .min()
}

/// Strip what sticks to a link in a sentence: `(`…`)`, quotes, and the
/// final `.`/`,`/`!`/`?`. A closing bracket stays when the link itself
/// opened one (`…/Foo_(bar)`).
fn trim_punctuation(mut run: &str) -> &str {
    run = run.trim_start_matches(['(', '[', '\'', '"', '<', '*']);
    loop {
        let Some(last) = run.chars().last() else {
            return run;
        };
        let unbalanced = |open: char| run.matches(open).count() < run.matches(last).count();
        let strip = match last {
            '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '"' | '*' => true,
            ')' => unbalanced('('),
            ']' => unbalanced('['),
            _ => false,
        };
        if !strip {
            return run;
        }
        run = &run[..run.len() - last.len_utf8()];
    }
}

/// At most `max` bytes of `text`, cut on a character boundary.
fn prefix_at_char_boundary(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// The checks and clean-up of [`normalize`], on an already-parsed URL.
/// Also used for every redirect target in [`expand`].
fn normalize_url(mut url: Url) -> Result<NormalizedUrl, AppError> {
    if url.scheme() != "https" && url.scheme() != "http" {
        return Err(invalid(format!("scheme {:?} not allowed", url.scheme())));
    }

    // The host must be a domain name from the whitelist — never a raw IP.
    let host = match url.host() {
        Some(Host::Domain(host)) => host.to_string(),
        Some(Host::Ipv4(_) | Host::Ipv6(_)) => {
            return Err(unsupported(format!("IP address host in {url}")));
        }
        None => return Err(invalid(format!("no host in {url}"))),
    };
    let platform = ALLOWED_HOSTS
        .iter()
        .find(|(allowed, _)| *allowed == host)
        .map(|(_, platform)| *platform)
        .ok_or_else(|| unsupported(format!("host {host:?} not in whitelist")))?;

    // `https://user:pass@host/` and `https://host:8443/` have no legitimate use here.
    if !url.username().is_empty() || url.password().is_some() {
        return Err(invalid("credentials in URL"));
    }
    if url.port().is_some() {
        return Err(invalid(format!("explicit port in {url}")));
    }

    // YouTube has many spellings of one video (`/shorts/ID`, `youtu.be/ID`,
    // `watch?v=ID&list=…`): rebuild the one canonical link from the id.
    if platform == Platform::YouTube {
        let id = youtube_video_id(&url, &host)
            .ok_or_else(|| unsupported(format!("no YouTube video id in {url}")))?;
        let url = Url::parse(&format!("https://www.youtube.com/watch?v={id}"))
            .map_err(|e| invalid(format!("YouTube id {id:?}: {e}")))?;
        return Ok(NormalizedUrl {
            url,
            platform,
            kind: UrlKind::Video,
        });
    }

    // X: `x.com/<user>/status/ID`, `twitter.com/…/status/ID/video/1`… all
    // become `x.com/i/status/ID` (no username: a renamed account keeps the
    // same cache key; no query: `?s=19&t=…` are share tokens).
    if platform == Platform::X {
        let id = x_post_id(&url).ok_or_else(|| unsupported(format!("no X post id in {url}")))?;
        let url = Url::parse(&format!("https://x.com/i/status/{id}"))
            .map_err(|e| invalid(format!("X id {id:?}: {e}")))?;
        return Ok(NormalizedUrl {
            url,
            platform,
            kind: UrlKind::Post,
        });
    }

    // From here on we only modify the URL; it is already known to be safe.
    // Changing http -> https is always allowed by the url crate, so the result is ignored.
    let _ = url.set_scheme("https");
    url.set_fragment(None);
    let canonical = canonical_host(platform, &host, url.path());
    url.set_host(Some(canonical))
        .map_err(|e| invalid(format!("cannot set host {canonical}: {e}")))?;
    clean_query(&mut url, platform);

    let kind = classify(&url, platform);
    if kind != UrlKind::ShortLink {
        strip_trailing_slash(&mut url);
    }
    Ok(NormalizedUrl {
        url,
        platform,
        kind,
    })
}

/// The 11-character video id of a YouTube link, or `None` for anything that
/// is not one video (channels, playlists, search…).
fn youtube_video_id(url: &Url, host: &str) -> Option<String> {
    let segments: Vec<&str> = url
        .path_segments()
        .map(|parts| parts.filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();
    let id = match segments.as_slice() {
        [id, ..] if host == "youtu.be" => id.to_string(),
        ["shorts" | "embed" | "live", id, ..] => id.to_string(),
        ["watch"] => url
            .query_pairs()
            .find(|(name, _)| name == "v")
            .map(|(_, value)| value.into_owned())?,
        _ => return None,
    };
    let valid = id.len() == YOUTUBE_ID_LEN
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    valid.then_some(id)
}

/// The numeric id of an X post (`/<user>/status/ID`, `/i/web/status/ID`),
/// or `None` for profiles, searches, lists…
fn x_post_id(url: &Url) -> Option<String> {
    let segments: Vec<&str> = url
        .path_segments()
        .map(|parts| parts.filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();
    let id = match segments.as_slice() {
        ["i", "web", "status", id, ..] | [_, "status", id, ..] => *id,
        _ => return None,
    };
    let valid = (1..=X_ID_MAX_LEN).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit());
    valid.then(|| id.to_string())
}

/// X post ids are 64-bit numbers: at most 20 digits.
const X_ID_MAX_LEN: usize = 20;

/// YouTube video ids are 11 characters of `A–Z a–z 0–9 - _`.
const YOUTUBE_ID_LEN: usize = 11;

/// One host per platform, so that the same post always gives the same URL
/// (= the same cache key). Short-link hosts are left alone.
/// `m.tiktok.com` stays only for its old `/v/<id>.html` links; yt-dlp does
/// not accept `m.tiktok.com/@user/video/…` ("No suitable extractor", seen in M5).
fn canonical_host<'a>(platform: Platform, host: &'a str, path: &str) -> &'a str {
    match (platform, host) {
        (Platform::TikTok, "vt.tiktok.com" | "vm.tiktok.com") => host,
        (Platform::TikTok, "m.tiktok.com") if path.starts_with("/v/") => host,
        (Platform::TikTok, _) => "www.tiktok.com",
        (Platform::Facebook, "fb.watch") => host,
        (Platform::Facebook, _) => "www.facebook.com",
        (Platform::Instagram, _) => "www.instagram.com",
        (Platform::YouTube, _) => "www.youtube.com",
        (Platform::X, _) => "x.com",
    }
}

/// Keep only the query parameters the platform needs to find the content.
fn clean_query(url: &mut Url, platform: Platform) {
    let kept_names: &[&str] = match platform {
        Platform::Facebook => FACEBOOK_KEPT_PARAMS,
        Platform::YouTube => &["v"],
        Platform::Instagram | Platform::TikTok | Platform::X => &[],
    };
    let kept: Vec<(String, String)> = url
        .query_pairs()
        .filter(|(name, _)| kept_names.contains(&name.as_ref()))
        .map(|(name, value)| (name.into_owned(), value.into_owned()))
        .collect();

    if kept.is_empty() {
        url.set_query(None); // no dangling "?"
    } else {
        url.query_pairs_mut().clear().extend_pairs(kept);
    }
}

/// `/reel/ABC/` and `/reel/ABC` are the same post; keep one spelling.
fn strip_trailing_slash(url: &mut Url) {
    let path = url.path();
    if path.len() > 1 && path.ends_with('/') {
        let trimmed = path.trim_end_matches('/').to_string();
        url.set_path(&trimmed);
    }
}

/// Guess what the link points to from its host and path.
fn classify(url: &Url, platform: Platform) -> UrlKind {
    let host = url.host_str().unwrap_or_default();
    // "/@user/video/123/" -> ["@user", "video", "123"]
    let segments: Vec<&str> = url
        .path_segments()
        .map(|parts| parts.filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();

    match platform {
        Platform::TikTok => match segments.as_slice() {
            _ if host == "vt.tiktok.com" || host == "vm.tiktok.com" => UrlKind::ShortLink,
            ["t", _, ..] => UrlKind::ShortLink,
            [user, "video", _, ..] if user.starts_with('@') => UrlKind::Video,
            [user, "photo", _, ..] if user.starts_with('@') => UrlKind::Photo,
            ["v", _] if host == "m.tiktok.com" => UrlKind::Video,
            _ => UrlKind::Unknown,
        },
        Platform::Instagram => match segments.as_slice() {
            // An optional username may come first: "/someone/reel/ABC".
            ["reel" | "reels" | "tv", _, ..] | [_, "reel" | "reels" | "tv", _, ..] => {
                UrlKind::Video
            }
            ["p", _, ..] | [_, "p", _, ..] => UrlKind::Post,
            ["stories", _, _, ..] => UrlKind::Post,
            _ => UrlKind::Unknown,
        },
        // Only reached through `normalize_url`, which returns YouTube early.
        Platform::YouTube => UrlKind::Video,
        Platform::X => UrlKind::Post,
        Platform::Facebook => match segments.as_slice() {
            _ if host == "fb.watch" => UrlKind::ShortLink,
            ["share", ..] => UrlKind::ShortLink,
            ["reel", _, ..] | ["watch", ..] | ["videos", ..] | [_, "videos", ..] => UrlKind::Video,
            [_, "posts", _, ..] | ["permalink.php"] | ["story.php"] => UrlKind::Post,
            ["photo" | "photo.php"] | [_, "photos", ..] => UrlKind::Photo,
            _ => UrlKind::Unknown,
        },
    }
}

/// Something that can look up where a short link redirects to.
///
/// The real implementation is [`HttpRedirects`]; tests use a fake one, so the
/// redirect logic can be tested without network access.
pub trait Redirects {
    /// Request `url` once **without following redirects** and return the
    /// redirect target (`Location`), or `None` if the server did not redirect.
    fn next_location(
        &self,
        url: &Url,
    ) -> impl Future<Output = Result<Option<Url>, AppError>> + Send;
}

/// Open a short link, hop by hop, until it becomes a normal content link.
///
/// A link that is not a short link is returned unchanged, with no request made.
pub async fn expand(
    mut link: NormalizedUrl,
    redirects: &impl Redirects,
) -> Result<NormalizedUrl, AppError> {
    let mut hops = 0;
    while link.kind == UrlKind::ShortLink {
        if hops == MAX_REDIRECTS {
            return Err(invalid(format!(
                "still a short link after {MAX_REDIRECTS} redirects: {link}"
            )));
        }
        hops += 1;

        let next = redirects.next_location(&link.url).await?.ok_or_else(|| {
            AppError::with_detail(
                ErrorCode::NotFound,
                format!("short link did not redirect: {link}"),
            )
        })?;
        // Check the target *before* anything connects to it.
        link = normalize_url(next.clone()).map_err(|e| AppError {
            code: e.code,
            detail: Some(format!(
                "redirect {link} -> {next} rejected: {:?}",
                e.detail
            )),
        })?;
    }
    Ok(link)
}

/// [`normalize`] then [`expand`]: everything needed before calling an extractor.
pub async fn resolve(input: &str, redirects: &impl Redirects) -> Result<NormalizedUrl, AppError> {
    expand(normalize(input)?, redirects).await
}

/// [`Redirects`] over real HTTP. Create once and reuse: the inner client keeps
/// a connection pool.
#[derive(Debug, Clone)]
pub struct HttpRedirects {
    client: reqwest::Client,
}

impl HttpRedirects {
    pub fn new(timeout: Duration) -> Result<Self, reqwest::Error> {
        let headers: HeaderMap = NAVIGATION_HEADERS
            .iter()
            .map(|&(name, value)| {
                (
                    HeaderName::from_static(name),
                    HeaderValue::from_static(value),
                )
            })
            .collect();
        let client = reqwest::Client::builder()
            .redirect(Policy::none()) // we follow redirects ourselves, one checked hop at a time
            .timeout(timeout)
            .user_agent(USER_AGENT)
            .default_headers(headers)
            .build()?;
        Ok(Self { client })
    }
}

impl Redirects for HttpRedirects {
    async fn next_location(&self, url: &Url) -> Result<Option<Url>, AppError> {
        let response = self.client.get(url.clone()).send().await.map_err(|e| {
            let code = if e.is_timeout() {
                ErrorCode::Timeout
            } else {
                ErrorCode::UpstreamBlocked
            };
            AppError::with_detail(code, format!("GET {url}: {e}"))
        })?;
        // The body is never read: dropping `response` closes it.
        let status = response.status();

        if status.is_redirection() {
            let location = response
                .headers()
                .get(LOCATION)
                .and_then(|value| value.to_str().ok())
                .ok_or_else(|| {
                    AppError::with_detail(
                        ErrorCode::UpstreamBlocked,
                        format!("{status} without Location from {url}"),
                    )
                })?;
            // `Location` may be relative ("/video/1"); resolve it against the current URL.
            let next = url
                .join(location)
                .map_err(|e| invalid(format!("bad Location {location:?} from {url}: {e}")))?;
            Ok(Some(next))
        } else if status.is_success() {
            Ok(None)
        } else if status.is_client_error() && status != reqwest::StatusCode::TOO_MANY_REQUESTS {
            // Unknown or deleted short code (fb.watch answers 400, others 404).
            Err(AppError::with_detail(
                ErrorCode::NotFound,
                format!("{status} from {url}"),
            ))
        } else {
            Err(AppError::with_detail(
                ErrorCode::UpstreamBlocked,
                format!("{status} from {url}"),
            ))
        }
    }
}

fn invalid(detail: impl Into<String>) -> AppError {
    AppError::with_detail(ErrorCode::InvalidUrl, detail)
}

fn unsupported(detail: impl Into<String>) -> AppError {
    AppError::with_detail(ErrorCode::UnsupportedPlatform, detail)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::Mutex;

    use Platform::{Facebook, Instagram, TikTok, X, YouTube};
    use UrlKind::{Photo, Post, ShortLink, Unknown, Video};

    /// What `normalize` should produce for one input.
    enum Expect {
        Ok(&'static str, Platform, UrlKind),
        Err(ErrorCode),
    }
    use Expect::Err as Rejected;
    use Expect::Ok as Accepted;

    const YT_WATCH: &str = "https://www.youtube.com/watch?v=iUhKSn4tEgk";
    const X_POST: &str = "https://x.com/i/status/2130244242207645826";

    #[test]
    fn normalize_table() {
        let long_input = format!("https://www.tiktok.com/@u/video/1?x={}", "a".repeat(3000));
        let cases: Vec<(&str, Expect)> = vec![
            // --- The 6 Phase 0 samples ---
            (
                "https://www.tiktok.com/@dung.mat_ket_noi/video/7658861391901740308",
                Accepted(
                    "https://www.tiktok.com/@dung.mat_ket_noi/video/7658861391901740308",
                    TikTok,
                    Video,
                ),
            ),
            (
                "https://vt.tiktok.com/ZSs8yMCkY/",
                Accepted("https://vt.tiktok.com/ZSs8yMCkY/", TikTok, ShortLink),
            ),
            (
                "https://www.instagram.com/reel/Dfre2NUSl2m/",
                Accepted(
                    "https://www.instagram.com/reel/Dfre2NUSl2m",
                    Instagram,
                    Video,
                ),
            ),
            (
                "https://www.instagram.com/p/DdYNUq4Fobo/",
                Accepted("https://www.instagram.com/p/DdYNUq4Fobo", Instagram, Post),
            ),
            (
                "https://www.facebook.com/reel/873327428427497/",
                Accepted(
                    "https://www.facebook.com/reel/873327428427497",
                    Facebook,
                    Video,
                ),
            ),
            (
                "https://www.facebook.com/100027667585148/posts/2125083911757174/",
                Accepted(
                    "https://www.facebook.com/100027667585148/posts/2125083911757174",
                    Facebook,
                    Post,
                ),
            ),
            // --- Tracking parameters removed ---
            (
                "https://www.instagram.com/reel/Dfre2NUSl2m/?igsh=MWQ1ZGUxMzBkMA==",
                Accepted(
                    "https://www.instagram.com/reel/Dfre2NUSl2m",
                    Instagram,
                    Video,
                ),
            ),
            (
                "https://www.tiktok.com/@u/video/123?is_from_webapp=1&sender_device=pc",
                Accepted("https://www.tiktok.com/@u/video/123", TikTok, Video),
            ),
            (
                // Real redirect target of the vt.tiktok.com sample.
                "https://www.tiktok.com/@i_miss.h/photo/7665534225449241877?_r=1&_t=ZS-9BdcvXWDpdU",
                Accepted(
                    "https://www.tiktok.com/@i_miss.h/photo/7665534225449241877",
                    TikTok,
                    Photo,
                ),
            ),
            (
                "https://m.facebook.com/watch/?v=123&mibextid=abc",
                Accepted("https://www.facebook.com/watch?v=123", Facebook, Video),
            ),
            (
                "https://m.facebook.com/story.php?story_fbid=111&id=222&ref=share",
                Accepted(
                    "https://www.facebook.com/story.php?story_fbid=111&id=222",
                    Facebook,
                    Post,
                ),
            ),
            (
                "https://www.facebook.com/photo/?fbid=999&set=a.1",
                Accepted("https://www.facebook.com/photo?fbid=999", Facebook, Photo),
            ),
            (
                "https://www.instagram.com/stories/someone/123/?utm_source=ig_story_item_share",
                Accepted(
                    "https://www.instagram.com/stories/someone/123",
                    Instagram,
                    Post,
                ),
            ),
            // --- Hosts made canonical, other clean-up ---
            (
                "https://web.facebook.com/reel/873327428427497?mibextid=xyz&rdid=1",
                Accepted(
                    "https://www.facebook.com/reel/873327428427497",
                    Facebook,
                    Video,
                ),
            ),
            (
                "https://instagr.am/p/ABC/",
                Accepted("https://www.instagram.com/p/ABC", Instagram, Post),
            ),
            (
                "instagram.com/p/ABC",
                Accepted("https://www.instagram.com/p/ABC", Instagram, Post),
            ),
            (
                "http://tiktok.com/@u/video/1",
                Accepted("https://www.tiktok.com/@u/video/1", TikTok, Video),
            ),
            (
                "  https://www.tiktok.com/@u/video/1#comments \n",
                Accepted("https://www.tiktok.com/@u/video/1", TikTok, Video),
            ),
            (
                "https://m.tiktok.com/@u/video/1",
                Accepted("https://www.tiktok.com/@u/video/1", TikTok, Video),
            ),
            (
                "https://m.tiktok.com/v/7658861391901740308.html",
                Accepted(
                    "https://m.tiktok.com/v/7658861391901740308.html",
                    TikTok,
                    Video,
                ),
            ),
            (
                "HTTPS://WWW.TIKTOK.COM/@u/video/1",
                Accepted("https://www.tiktok.com/@u/video/1", TikTok, Video),
            ),
            (
                "https://www.instagram.com/someone/",
                Accepted("https://www.instagram.com/someone", Instagram, Unknown),
            ),
            // --- Short links (normalize only marks them; expand opens them) ---
            (
                "https://fb.watch/abc123/?mibextid=x",
                Accepted("https://fb.watch/abc123/", Facebook, ShortLink),
            ),
            (
                "https://www.facebook.com/share/r/1ABCdef/",
                Accepted(
                    "https://www.facebook.com/share/r/1ABCdef/",
                    Facebook,
                    ShortLink,
                ),
            ),
            (
                "https://www.tiktok.com/t/ZT8abc/",
                Accepted("https://www.tiktok.com/t/ZT8abc/", TikTok, ShortLink),
            ),
            // --- YouTube (M30): every video link becomes watch?v=<id> ---
            (
                "https://youtube.com/shorts/iUhKSn4tEgk?si=abcdEFGHijklMNOP",
                Accepted(YT_WATCH, YouTube, Video),
            ),
            (
                "https://www.youtube.com/shorts/iUhKSn4tEgk/",
                Accepted(YT_WATCH, YouTube, Video),
            ),
            (
                "https://m.youtube.com/shorts/iUhKSn4tEgk",
                Accepted(YT_WATCH, YouTube, Video),
            ),
            (
                "https://youtu.be/iUhKSn4tEgk?si=abc&t=3",
                Accepted(YT_WATCH, YouTube, Video),
            ),
            (
                "https://www.youtube.com/watch?v=iUhKSn4tEgk&list=PL1&index=2&pp=x",
                Accepted(YT_WATCH, YouTube, Video),
            ),
            (
                "youtube.com/watch?feature=share&v=iUhKSn4tEgk",
                Accepted(YT_WATCH, YouTube, Video),
            ),
            (
                "https://www.youtube.com/embed/iUhKSn4tEgk",
                Accepted(YT_WATCH, YouTube, Video),
            ),
            (
                "https://www.youtube.com/live/iUhKSn4tEgk?feature=shared",
                Accepted(YT_WATCH, YouTube, Video),
            ),
            (
                "https://www.youtube.com/@SomeChannel",
                Rejected(ErrorCode::UnsupportedPlatform),
            ),
            (
                "https://www.youtube.com/playlist?list=PL1",
                Rejected(ErrorCode::UnsupportedPlatform),
            ),
            (
                "https://www.youtube.com/watch?v=x",
                Rejected(ErrorCode::UnsupportedPlatform),
            ),
            (
                "https://youtu.be/iUhKSn4tEgk%2F..%2Fx",
                Rejected(ErrorCode::UnsupportedPlatform),
            ),
            (
                "https://music.youtube.com/watch?v=iUhKSn4tEgk",
                Rejected(ErrorCode::UnsupportedPlatform),
            ),
            // --- X (M31): every post link becomes x.com/i/status/<id> ---
            (
                "https://x.com/ishtwts/status/2130244242207645826?a=FakeShareToken0001x&s=19",
                Accepted(X_POST, X, Post),
            ),
            (
                "https://twitter.com/someone/status/2130244242207645826?s=20&t=abcDEF",
                Accepted(X_POST, X, Post),
            ),
            (
                "https://mobile.twitter.com/someone/status/2130244242207645826/video/1",
                Accepted(X_POST, X, Post),
            ),
            (
                "http://www.x.com/someone/status/2130244242207645826/photo/2#m",
                Accepted(X_POST, X, Post),
            ),
            (
                "x.com/i/web/status/2130244242207645826",
                Accepted(X_POST, X, Post),
            ),
            (
                "https://x.com/i/status/2130244242207645826/",
                Accepted(X_POST, X, Post),
            ),
            (
                "https://x.com/someone",
                Rejected(ErrorCode::UnsupportedPlatform),
            ),
            (
                "https://x.com/search?q=cats",
                Rejected(ErrorCode::UnsupportedPlatform),
            ),
            (
                "https://x.com/someone/status/12ab",
                Rejected(ErrorCode::UnsupportedPlatform),
            ),
            (
                "https://x.com/someone/status/123456789012345678901",
                Rejected(ErrorCode::UnsupportedPlatform),
            ),
            (
                "https://t.co/AbCdEf123",
                Rejected(ErrorCode::UnsupportedPlatform),
            ),
            (
                "https://x.com.evil.com/someone/status/1",
                Rejected(ErrorCode::UnsupportedPlatform),
            ),
            // --- Wrong domain / look-alikes ---
            (
                "https://vimeo.com/123456",
                Rejected(ErrorCode::UnsupportedPlatform),
            ),
            (
                "https://youtube.com.evil.com/watch?v=iUhKSn4tEgk",
                Rejected(ErrorCode::UnsupportedPlatform),
            ),
            (
                "https://evil-tiktok.com/@u/video/1",
                Rejected(ErrorCode::UnsupportedPlatform),
            ),
            (
                "https://tiktok.com.evil.com/@u/video/1",
                Rejected(ErrorCode::UnsupportedPlatform),
            ),
            (
                "https://www.tiktok.com@evil.com/", // real host is evil.com
                Rejected(ErrorCode::UnsupportedPlatform),
            ),
            (
                "https://www.tіktok.com/@u/video/1", // Cyrillic "і"
                Rejected(ErrorCode::UnsupportedPlatform),
            ),
            (
                "https://www.tiktok.com./@u/video/1", // trailing dot
                Rejected(ErrorCode::UnsupportedPlatform),
            ),
            (
                "https://l.facebook.com/l.php?u=https://evil.com",
                Rejected(ErrorCode::UnsupportedPlatform),
            ),
            // --- Internal addresses (SSRF) ---
            (
                "https://127.0.0.1/x",
                Rejected(ErrorCode::UnsupportedPlatform),
            ),
            ("http://[::1]/", Rejected(ErrorCode::UnsupportedPlatform)),
            (
                "http://169.254.169.254/latest",
                Rejected(ErrorCode::UnsupportedPlatform),
            ),
            (
                "http://localhost/",
                Rejected(ErrorCode::UnsupportedPlatform),
            ),
            // --- Not a usable URL ---
            ("", Rejected(ErrorCode::InvalidUrl)),
            ("   ", Rejected(ErrorCode::InvalidUrl)),
            ("not a url", Rejected(ErrorCode::InvalidUrl)),
            ("javascript:alert(1)", Rejected(ErrorCode::InvalidUrl)),
            ("file:///etc/passwd", Rejected(ErrorCode::InvalidUrl)),
            ("ftp://www.tiktok.com/x", Rejected(ErrorCode::InvalidUrl)),
            (
                "https://user:pw@www.tiktok.com/@u/video/1",
                Rejected(ErrorCode::InvalidUrl),
            ),
            (
                "https://www.tiktok.com:8443/@u/video/1",
                Rejected(ErrorCode::InvalidUrl),
            ),
            (long_input.as_str(), Rejected(ErrorCode::InvalidUrl)),
        ];
        assert!(cases.len() >= 25);

        for (input, expected) in cases {
            let result = normalize(input);
            match expected {
                Accepted(url, platform, kind) => {
                    let got = result.unwrap_or_else(|e| panic!("{input:?} rejected: {e:?}"));
                    assert_eq!(got.as_str(), url, "url for {input:?}");
                    assert_eq!(got.platform(), platform, "platform for {input:?}");
                    assert_eq!(got.kind(), kind, "kind for {input:?}");
                }
                Rejected(code) => match result {
                    Ok(got) => panic!("{input:?} accepted as {got}, expected {code:?}"),
                    Err(e) => assert_eq!(e.code, code, "error for {input:?}: {:?}", e.detail),
                },
            }
        }
    }

    /// Fake [`Redirects`]: answers from a fixed table and records every URL it
    /// was asked about, so tests can check what *would* have been fetched.
    #[derive(Default)]
    struct FakeRedirects {
        table: HashMap<&'static str, &'static str>,
        requested: Mutex<Vec<String>>,
    }

    impl FakeRedirects {
        fn new(pairs: &[(&'static str, &'static str)]) -> Self {
            Self {
                table: pairs.iter().copied().collect(),
                requested: Mutex::default(),
            }
        }

        fn requested(&self) -> Vec<String> {
            self.requested.lock().unwrap().clone()
        }
    }

    impl Redirects for FakeRedirects {
        async fn next_location(&self, url: &Url) -> Result<Option<Url>, AppError> {
            self.requested.lock().unwrap().push(url.to_string());
            Ok(self
                .table
                .get(url.as_str())
                .map(|target| Url::parse(target).unwrap()))
        }
    }

    #[tokio::test]
    async fn normal_link_is_not_fetched() {
        let fake = FakeRedirects::default();
        let link = resolve("https://www.instagram.com/reel/ABC/", &fake)
            .await
            .unwrap();
        assert_eq!(link.as_str(), "https://www.instagram.com/reel/ABC");
        assert!(fake.requested().is_empty());
    }

    #[tokio::test]
    async fn tiktok_short_link_is_expanded_and_cleaned() {
        let fake = FakeRedirects::new(&[(
            "https://vt.tiktok.com/ZSs8yMCkY/",
            "https://www.tiktok.com/@i_miss.h/photo/7665534225449241877?_r=1&_t=ZS-9BdcvXWDpdU",
        )]);
        let link = resolve("https://vt.tiktok.com/ZSs8yMCkY/", &fake)
            .await
            .unwrap();
        assert_eq!(
            link.as_str(),
            "https://www.tiktok.com/@i_miss.h/photo/7665534225449241877"
        );
        assert_eq!(link.kind(), Photo);
        // The final content page itself is never requested.
        assert_eq!(fake.requested(), ["https://vt.tiktok.com/ZSs8yMCkY/"]);
    }

    #[tokio::test]
    async fn two_hops_are_followed() {
        let fake = FakeRedirects::new(&[
            (
                "https://fb.watch/abc/",
                "https://www.facebook.com/share/v/XYZ/",
            ),
            (
                "https://www.facebook.com/share/v/XYZ/",
                "https://m.facebook.com/reel/42/?mibextid=1",
            ),
        ]);
        let link = resolve("https://fb.watch/abc/", &fake).await.unwrap();
        assert_eq!(link.as_str(), "https://www.facebook.com/reel/42");
        assert_eq!(link.kind(), Video);
        assert_eq!(fake.requested().len(), 2);
    }

    #[tokio::test]
    async fn redirect_outside_whitelist_is_rejected_without_fetching_it() {
        for target in [
            "https://evil.example/",
            "http://169.254.169.254/latest/meta-data/",
            "http://127.0.0.1:6379/",
            "https://l.facebook.com/l.php?u=https%3A%2F%2Fevil.example",
        ] {
            let fake = FakeRedirects::new(&[("https://vt.tiktok.com/ZS1/", target)]);
            let err = resolve("https://vt.tiktok.com/ZS1/", &fake)
                .await
                .unwrap_err();
            assert_eq!(err.code, ErrorCode::UnsupportedPlatform, "target {target}");
            assert_eq!(fake.requested(), ["https://vt.tiktok.com/ZS1/"]);
        }
    }

    #[tokio::test]
    async fn redirect_loop_stops_after_max_hops() {
        let fake = FakeRedirects::new(&[
            ("https://vt.tiktok.com/A/", "https://vm.tiktok.com/B/"),
            ("https://vm.tiktok.com/B/", "https://vt.tiktok.com/A/"),
        ]);
        let err = resolve("https://vt.tiktok.com/A/", &fake)
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidUrl);
        assert_eq!(fake.requested().len(), MAX_REDIRECTS);
    }

    #[tokio::test]
    async fn short_link_without_redirect_is_not_found() {
        let fake = FakeRedirects::default();
        let err = resolve("https://vt.tiktok.com/gone/", &fake)
            .await
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::NotFound);
    }
}
