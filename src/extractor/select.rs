//! Choosing what to offer from yt-dlp's long list of formats (system-design §9).
//!
//! For each video we offer at most 3 options:
//!
//! 1. **Default** (`formats[0]`): the best *progressive* file (picture + sound
//!    in one file) that plays everywhere (h264). Streams directly, can resume.
//! 2. **Better quality** when there is one:
//!    - a progressive h265 file (TikTok 1080p), or
//!    - a picture-only + sound-only pair joined by ffmpeg (`Source::Muxed`;
//!      Instagram 1080p VP9, Facebook 1440p AV1).
//! 3. **Another size** of the default kind (Facebook "SD").
//!
//! Photos become one "original image" option each.

use std::cmp::{Ordering, Reverse};
use std::collections::HashMap;

use url::{Host, Url};

use super::ytdlp::{RawFormat, RawInfo};
use super::{ExtractError, ExtractErrorKind, Limits};
use crate::model::{Compat, Format, MediaInfo, MediaItem, MediaKind, Remote, Source};
use crate::platform::Platform;

pub const MAX_FORMATS_PER_ITEM: usize = 3;

/// Instagram/Facebook do not report the size of their progressive files.
/// Phase 0 measured 720p on both, so a joined (muxed) version is only offered
/// when its picture is larger than this.
pub const ASSUMED_PROGRESSIVE_RESOLUTION: u32 = 720;

/// Label of a photo's only option.
pub const IMAGE_LABEL: &str = "Ảnh gốc";

/// Request headers worth keeping from yt-dlp's `http_headers` (plus `Cookie`,
/// built from `cookies`). The others (`Accept`, `Sec-Fetch-Mode`…) are not
/// needed by the CDNs (Phase 0) and would only make download tokens longer.
const KEPT_HEADERS: &[&str] = &["user-agent", "referer"];

/// Words of a Set-Cookie string that are attributes, not cookies.
const COOKIE_ATTRIBUTES: &[&str] = &["domain", "path", "expires", "max-age", "samesite"];

const TITLE_MAX_CHARS: usize = 100;

/// YouTube is for short videos only (Shorts are at most 3 minutes), whatever
/// `MAX_DURATION_SECS` says (M30).
pub const YOUTUBE_MAX_DURATION_SECS: u64 = 180;

/// When a video has no file with picture and sound together (YouTube), how
/// many joined sizes to offer: 1080p and 720p.
const MUXED_ONLY_SIZES: usize = 2;

/// Standard names for video sizes, largest first.
const RESOLUTION_STEPS: &[u32] = &[2160, 1440, 1080, 720, 540, 480, 360, 240, 144];

/// Build a [`MediaInfo`] from yt-dlp's JSON.
pub fn from_ytdlp(
    info: RawInfo,
    platform: Platform,
    limits: &Limits,
) -> Result<MediaInfo, ExtractError> {
    let limits = &limits_for(platform, limits);
    check_duration(info.duration, limits)?;
    let title = post_title(info.description.as_deref(), info.title.as_deref());
    let author = info.uploader.clone().or_else(|| info.channel.clone());
    // X: the post id, as in the link (a one-video post's `id` is the video's).
    let id = match platform {
        Platform::X => info.display_id.clone().or_else(|| info.id.clone()),
        _ => info.id.clone(),
    }
    .unwrap_or_default();
    let duration = info.duration;
    let parent_headers = info.http_headers.clone();

    // A carousel is a playlist whose entries are the photos/videos.
    let entries = if info.entries.is_empty() {
        vec![info]
    } else {
        info.entries
    };

    let mut items = Vec::new();
    let mut skipped_too_large = false;
    for entry in &entries {
        match item_from_entry(entry, items.len(), &parent_headers, platform, limits) {
            Ok(Some(item)) => items.push(item),
            Ok(None) => {}
            Err(e) if e.kind == ExtractErrorKind::TooLarge => skipped_too_large = true,
            Err(e) => return Err(e),
        }
    }
    if items.is_empty() {
        return Err(if skipped_too_large {
            ExtractError::new(ExtractErrorKind::TooLarge, "every format is over the limit")
        } else {
            ExtractError::new(ExtractErrorKind::NoMedia, "no usable format or image")
        });
    }

    Ok(MediaInfo {
        platform,
        id,
        title,
        author,
        duration,
        items,
    })
}

/// The limits for one platform: YouTube has its own, shorter duration limit.
fn limits_for(platform: Platform, limits: &Limits) -> Limits {
    let mut limits = *limits;
    if platform == Platform::YouTube {
        limits.max_duration_secs = limits.max_duration_secs.min(YOUTUBE_MAX_DURATION_SECS);
    }
    limits
}

fn check_duration(duration: Option<f64>, limits: &Limits) -> Result<(), ExtractError> {
    match duration {
        Some(secs) if secs > limits.max_duration_secs as f64 => Err(ExtractError::new(
            ExtractErrorKind::TooLong,
            format!("duration {secs}s > {}s", limits.max_duration_secs),
        )),
        _ => Ok(()),
    }
}

/// One entry → one item. `Ok(None)` = nothing usable in this entry.
fn item_from_entry(
    entry: &RawInfo,
    index: usize,
    parent_headers: &HashMap<String, String>,
    platform: Platform,
    limits: &Limits,
) -> Result<Option<MediaItem>, ExtractError> {
    check_duration(entry.duration, limits)?;
    let headers = if entry.http_headers.is_empty() {
        parent_headers
    } else {
        &entry.http_headers
    };

    // No formats at all = a photo (Instagram, with --ignore-no-formats-error).
    if entry.formats.is_empty() {
        return Ok(image_item(entry, index, headers));
    }

    let formats = video_formats(&entry.formats, headers, platform, limits)?;
    if formats.is_empty() {
        return Ok(None);
    }
    let thumbnail = entry
        .thumbnail
        .as_deref()
        .or_else(|| entry.thumbnails.last().map(|t| t.url.as_str()))
        .and_then(|url| remote(url, headers, None));
    Ok(Some(MediaItem {
        index,
        kind: MediaKind::Video,
        thumbnail,
        formats,
    }))
}

/// Instagram lists each photo in several sizes; the **last** one is the
/// original (no `p640x640`-style cropping in its URL).
fn image_item(
    entry: &RawInfo,
    index: usize,
    headers: &HashMap<String, String>,
) -> Option<MediaItem> {
    let best = entry.thumbnails.last();
    let url = best
        .map(|t| t.url.as_str())
        .or(entry.thumbnail.as_deref())?;
    let source = remote(url, headers, None)?;
    let format = Format {
        label: IMAGE_LABEL.to_string(),
        ext: ext_from_url(&source.url).unwrap_or_else(|| "jpg".to_string()),
        resolution: best.and_then(|t| short_side(t.width, t.height)),
        filesize: None,
        has_audio: false,
        compat: Compat::Universal,
        source: Source::Direct(source.clone()),
    };
    Some(MediaItem {
        index,
        kind: MediaKind::Image,
        thumbnail: Some(source),
        formats: vec![format],
    })
}

/// Which tracks a format has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tracks {
    VideoAndAudio,
    VideoOnly,
    AudioOnly,
}

/// Video codec family, as far as compatibility is concerned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Codec {
    H264,
    /// h265, VP9, AV1…
    Modern,
    /// JSON said `null`. Phase 0: IG/FB progressive files are h264 in practice.
    Unknown,
}

impl Codec {
    fn compat(self) -> Compat {
        match self {
            Codec::H264 | Codec::Unknown => Compat::Universal,
            Codec::Modern => Compat::Limited,
        }
    }
}

/// A format that passed the basic filters, with the facts we sort on.
#[derive(Debug)]
struct Candidate<'a> {
    raw: &'a RawFormat,
    remote: Remote,
    tracks: Tracks,
    codec: Codec,
    resolution: Option<u32>,
    filesize: Option<u64>,
}

impl<'a> Candidate<'a> {
    fn new(raw: &'a RawFormat, entry_headers: &HashMap<String, String>) -> Option<Self> {
        // Only plain file downloads (no m3u8 / DASH manifests).
        if let Some(protocol) = raw.protocol.as_deref()
            && protocol != "https"
            && protocol != "http"
        {
            return None;
        }
        // TikTok's "download" format carries a watermark.
        let watermarked = raw.format_id.as_deref() == Some("download")
            || raw
                .format_note
                .as_deref()
                .is_some_and(|note| note.contains("watermark"));
        if watermarked {
            return None;
        }
        let headers = if raw.http_headers.is_empty() {
            entry_headers
        } else {
            &raw.http_headers
        };
        let remote = remote(raw.url.as_deref()?, headers, raw.cookies.as_deref())?;

        let ext = raw.ext.as_deref().unwrap_or_default();
        let tracks = match (raw.vcodec.as_deref(), raw.acodec.as_deref()) {
            (Some("none"), _) => Tracks::AudioOnly,
            (_, Some("none")) => Tracks::VideoOnly,
            (None, _) if matches!(ext, "m4a" | "mp3" | "aac" | "opus") => Tracks::AudioOnly,
            _ => Tracks::VideoAndAudio, // `null` = unknown, assume both (Phase 0)
        };
        let codec = match raw.vcodec.as_deref() {
            None => Codec::Unknown,
            Some(v) if v.starts_with("avc") || v.starts_with("h264") => Codec::H264,
            Some(_) => Codec::Modern,
        };
        Some(Self {
            raw,
            remote,
            tracks,
            codec,
            resolution: short_side(raw.width, raw.height),
            filesize: raw.filesize.or(raw.filesize_approx).map(|n| n as u64),
        })
    }

    fn format_id(&self) -> &str {
        self.raw.format_id.as_deref().unwrap_or_default()
    }

    fn ext(&self) -> &str {
        self.raw.ext.as_deref().unwrap_or_default()
    }

    fn tbr(&self) -> f64 {
        self.raw.tbr.unwrap_or(0.0)
    }

    fn label(&self) -> String {
        match self.resolution {
            Some(px) => resolution_label(px),
            None if self.format_id() == "sd" => "SD".to_string(),
            None => "HD".to_string(),
        }
    }

    /// A single-file option.
    fn to_format(&self) -> Format {
        Format {
            label: self.label(),
            ext: self.raw.ext.clone().unwrap_or_else(|| "mp4".to_string()),
            resolution: self.resolution,
            filesize: self.filesize,
            has_audio: true,
            compat: self.codec.compat(),
            source: Source::Direct(self.remote.clone()),
        }
    }
}

/// Better first: larger picture, then "hd" over "sd", then higher bitrate.
fn better(a: &Candidate, b: &Candidate) -> Ordering {
    let key = |c: &Candidate| (c.resolution.unwrap_or(0), c.format_id() == "hd");
    key(b)
        .cmp(&key(a))
        .then(b.tbr().total_cmp(&a.tbr()))
        .then(b.filesize.cmp(&a.filesize))
}

fn video_formats(
    raw: &[RawFormat],
    headers: &HashMap<String, String>,
    platform: Platform,
    limits: &Limits,
) -> Result<Vec<Format>, ExtractError> {
    let all: Vec<Candidate> = raw
        .iter()
        .filter_map(|f| Candidate::new(f, headers))
        // YouTube's only file with picture + sound is 360p (format 18):
        // offering it first would hide the 1080p / 720p joined ones (M30).
        .filter(|c| !(platform == Platform::YouTube && c.tracks == Tracks::VideoAndAudio))
        .collect();
    let fits = |size: Option<u64>| size.is_none_or(|s| s <= limits.max_filesize_bytes);
    let (fitting, too_big): (Vec<Candidate>, Vec<Candidate>) =
        all.into_iter().partition(|c| fits(c.filesize));

    let sorted = |keep: &dyn Fn(&Candidate) -> bool| {
        let mut list: Vec<&Candidate> = fitting.iter().filter(|c| keep(c)).collect();
        list.sort_by(|a, b| better(a, b));
        list
    };
    let universal = sorted(&|c| c.tracks == Tracks::VideoAndAudio && c.codec != Codec::Modern);
    let modern = sorted(&|c| c.tracks == Tracks::VideoAndAudio && c.codec == Codec::Modern);
    let mut video_only = sorted(&|c| c.tracks == Tracks::VideoOnly && c.ext() == "mp4");
    // Same size: h264 first (plays everywhere). YouTube lists every size in
    // h264, VP9 and AV1.
    video_only.sort_by(|a, b| {
        let key = |c: &Candidate| (c.resolution.unwrap_or(0), c.codec == Codec::H264);
        key(b).cmp(&key(a)).then(b.tbr().total_cmp(&a.tbr()))
    });
    let mut audio_only =
        sorted(&|c| c.tracks == Tracks::AudioOnly && matches!(c.ext(), "m4a" | "mp4"));
    audio_only.sort_by(|a, b| better_audio(a, b));

    // 1. The default: plays everywhere if at all possible.
    let default_from_universal = !universal.is_empty();
    let default = universal.first().or(modern.first()).map(|c| c.to_format());
    let default_resolution = match &default {
        Some(f) => f.resolution.unwrap_or(ASSUMED_PROGRESSIVE_RESOLUTION),
        None => 0,
    };

    let mut extras: Vec<Format> = Vec::new();
    // 2a. Better progressive file in a modern codec (TikTok h265 1080p).
    if default_from_universal
        && let Some(best) = modern.first()
        && best.resolution.unwrap_or(0) > default_resolution
    {
        extras.push(best.to_format());
    }
    // 2b. Better picture available only as separate video + audio → join them.
    //     With no progressive file at all (YouTube), joining is the only way,
    //     so offer a smaller size too.
    if let Some(audio) = audio_only.first() {
        let sizes = if default.is_none() {
            MUXED_ONLY_SIZES
        } else {
            1
        };
        let mut offered: Vec<String> = Vec::new();
        for video in &video_only {
            if offered.len() == sizes || video.resolution.unwrap_or(0) <= default_resolution {
                break;
            }
            let label = video.label();
            let filesize = video.filesize.zip(audio.filesize).map(|(v, a)| v + a);
            if offered.contains(&label) || !fits(filesize) {
                continue;
            }
            extras.push(Format {
                label: label.clone(),
                ext: "mp4".to_string(),
                resolution: video.resolution,
                filesize,
                has_audio: true,
                compat: video.codec.compat(),
                source: Source::Muxed {
                    video: video.remote.clone(),
                    audio: audio.remote.clone(),
                },
            });
            offered.push(label);
        }
    }
    // 3. Other sizes of the default kind, one per label (Facebook "SD").
    //    Duplicates (Instagram's identical 1/2/3, TikTok's two CDN copies) share a label.
    if let Some(default) = &default {
        for candidate in universal.iter().skip(1) {
            let label = candidate.label();
            if label != default.label && extras.iter().all(|f| f.label != label) {
                extras.push(candidate.to_format());
            }
        }
    }

    extras.sort_by_key(|f| Reverse(f.resolution)); // largest first; None (SD) last
    let chosen: Vec<Format> = default
        .into_iter()
        .chain(extras)
        .take(MAX_FORMATS_PER_ITEM)
        .collect();
    // Nothing left, and it is because of the size limit (not a lack of formats).
    if chosen.is_empty() && !too_big.is_empty() {
        return Err(ExtractError::new(
            ExtractErrorKind::TooLarge,
            format!("no format under {} bytes", limits.max_filesize_bytes),
        ));
    }
    Ok(chosen)
}

/// Better sound track first: the original language (YouTube also lists
/// AI-dubbed copies), then not a "DRC" (volume-compressed) copy, then bitrate.
fn better_audio(a: &Candidate, b: &Candidate) -> Ordering {
    let key = |c: &Candidate| {
        let drc = c
            .raw
            .format_note
            .as_deref()
            .is_some_and(|note| note.contains("DRC"));
        (c.raw.language_preference.unwrap_or(0), !drc)
    };
    key(b).cmp(&key(a)).then(b.tbr().total_cmp(&a.tbr()))
}

/// A URL we are willing to download from later: http(s) and a real domain
/// name (no IP address, no `localhost`). Which CDN domains exactly is checked
/// again when downloading (M6).
pub(crate) fn safe_url(raw: &str) -> Option<Url> {
    let url = Url::parse(raw).ok()?;
    if url.scheme() != "https" && url.scheme() != "http" {
        return None;
    }
    match url.host() {
        Some(Host::Domain(host)) if host != "localhost" && !host.ends_with(".localhost") => {
            Some(url)
        }
        _ => None,
    }
}

fn remote(url: &str, headers: &HashMap<String, String>, cookies: Option<&str>) -> Option<Remote> {
    let url = safe_url(url)?;
    let mut kept: Vec<(String, String)> = headers
        .iter()
        .filter(|(name, _)| KEPT_HEADERS.contains(&name.to_ascii_lowercase().as_str()))
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect();
    kept.sort(); // HashMap order is random; keep the output stable
    if let Some(cookie) = cookies.and_then(cookie_header) {
        kept.push(("Cookie".to_string(), cookie));
    }
    Some(Remote { url, headers: kept })
}

/// Turn yt-dlp's Set-Cookie-like string into a `Cookie:` header value.
///
/// `ttwid=1; Domain=.tiktok.com; Path=/; Secure; tt_chain_token="abc"`
/// becomes `ttwid=1; tt_chain_token=abc`. The quotes **must** go: TikTok's
/// CDN answers 403 when they are sent (Phase 0).
pub fn cookie_header(raw: &str) -> Option<String> {
    let pairs: Vec<String> = raw
        .split(';')
        .filter_map(|part| {
            let (name, value) = part.trim().split_once('=')?; // "Secure" has no '='
            let name = name.trim();
            if name.is_empty() || COOKIE_ATTRIBUTES.contains(&name.to_ascii_lowercase().as_str()) {
                return None;
            }
            Some(format!("{name}={}", value.trim().trim_matches('"')))
        })
        .collect();
    (!pairs.is_empty()).then(|| pairs.join("; "))
}

/// Width × height → the short side (1080 for 1080×1920).
pub(crate) fn short_side(width: Option<u32>, height: Option<u32>) -> Option<u32> {
    match (width.filter(|w| *w > 0), height.filter(|h| *h > 0)) {
        (Some(w), Some(h)) => Some(w.min(h)),
        (None, Some(px)) | (Some(px), None) => Some(px),
        (None, None) => None,
    }
}

/// 576 → "540p", 1080 → "1080p": round down to the nearest standard size.
pub fn resolution_label(px: u32) -> String {
    let step = RESOLUTION_STEPS
        .iter()
        .find(|step| **step <= px)
        .copied()
        .unwrap_or(px);
    format!("{step}p")
}

/// "photo.JPEG?x=1" → "jpg".
pub(crate) fn ext_from_url(url: &Url) -> Option<String> {
    let name = url.path_segments()?.next_back()?;
    let (_, ext) = name.rsplit_once('.')?;
    let ext = ext.to_ascii_lowercase();
    match ext.as_str() {
        "jpeg" => Some("jpg".to_string()),
        "jpg" | "png" | "webp" | "heic" | "gif" | "mp4" | "m4a" | "mp3" => Some(ext),
        _ => None,
    }
}

/// The post's text: first line of the description (Facebook titles are full of
/// view counts), else the title; at most 100 characters.
pub(crate) fn post_title(description: Option<&str>, title: Option<&str>) -> Option<String> {
    let first_line = |text: &str| {
        text.lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .map(str::to_string)
    };
    let text = description
        .and_then(first_line)
        .or_else(|| title.and_then(first_line))?;
    Some(text.chars().take(TITLE_MAX_CHARS).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookie_quotes_and_attributes_are_removed() {
        let raw = "ttwid=1%7Cabc; Domain=.tiktok.com; Path=/; Secure; Expires=1826523298; \
                   tt_csrf_token=xyz; Domain=.tiktok.com; Path=/; Secure; \
                   tt_chain_token=\"bhKJ/J23==\"; Domain=.tiktok.com; Path=/; Secure; Expires=1810971299";
        assert_eq!(
            cookie_header(raw).unwrap(),
            "ttwid=1%7Cabc; tt_csrf_token=xyz; tt_chain_token=bhKJ/J23=="
        );
        assert_eq!(cookie_header(""), None);
        assert_eq!(cookie_header("Secure; Path=/"), None);
    }

    #[test]
    fn resolution_labels() {
        assert_eq!(resolution_label(576), "540p"); // TikTok 576×1024
        assert_eq!(resolution_label(720), "720p");
        assert_eq!(resolution_label(1080), "1080p");
        assert_eq!(resolution_label(1440), "1440p");
        assert_eq!(resolution_label(100), "100p");
        assert_eq!(short_side(Some(1080), Some(1920)), Some(1080));
        assert_eq!(short_side(Some(1280), Some(720)), Some(720));
        assert_eq!(short_side(None, None), None);
        assert_eq!(short_side(Some(0), Some(0)), None);
    }

    #[test]
    fn only_safe_download_urls() {
        assert!(safe_url("https://v16-webapp-prime.tiktok.com/video/x").is_some());
        assert!(safe_url("http://127.0.0.1/x").is_none());
        assert!(safe_url("https://[::1]/x").is_none());
        assert!(safe_url("http://localhost:8080/x").is_none());
        assert!(safe_url("file:///etc/passwd").is_none());
        assert!(safe_url("not a url").is_none());
    }

    #[test]
    fn extensions_and_titles() {
        let url = |s| Url::parse(s).unwrap();
        assert_eq!(
            ext_from_url(&url("https://a.b/x/1.JPEG?s=1")).as_deref(),
            Some("jpg")
        );
        assert_eq!(
            ext_from_url(&url("https://a.b/x/1.png")).as_deref(),
            Some("png")
        );
        assert_eq!(ext_from_url(&url("https://a.b/x/noext")), None);

        assert_eq!(
            post_title(
                Some("\n  First line \nsecond"),
                Some("213K views · 7.7K reactions")
            ),
            Some("First line".to_string())
        );
        assert_eq!(
            post_title(Some(""), Some("Title")),
            Some("Title".to_string())
        );
        assert_eq!(post_title(None, None), None);
        assert_eq!(
            post_title(Some(&"á".repeat(500)), None)
                .unwrap()
                .chars()
                .count(),
            100
        );
    }

    #[test]
    fn hls_and_watermarked_formats_are_dropped() {
        let base = RawFormat {
            url: Some("https://cdn.example/v.mp4".into()),
            ..Default::default()
        };
        let headers = HashMap::new();
        let hls = RawFormat {
            protocol: Some("m3u8_native".into()),
            ..base.clone()
        };
        let watermarked = RawFormat {
            format_id: Some("download".into()),
            ..base.clone()
        };
        assert!(Candidate::new(&hls, &headers).is_none());
        assert!(Candidate::new(&watermarked, &headers).is_none());
        assert!(Candidate::new(&base, &headers).is_some());
    }
}
