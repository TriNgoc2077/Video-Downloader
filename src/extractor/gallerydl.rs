//! gallery-dl: TikTok photo slideshows, Facebook photo posts (yt-dlp does
//! not handle them, Phase 0) and X posts with photos only (M31).
//!
//! `gallery-dl -j` prints a JSON list of "messages":
//!
//! ```text
//! [2, {post metadata}]                 a directory (= the post)
//! [3, "https://cdn/…", {file metadata}] one file to download
//! [-1, {"error": "HttpError", "message": "'401 Unauthorized' for …"}]
//! ```
//!
//! It exits with code 0 even on failure: errors come either as a `-1`
//! message, or as an empty list plus an `[error]` line on stderr.

use std::path::PathBuf;
use std::sync::Arc;

use serde::Deserialize;
use serde_json::Value;
use url::Url;

use super::process::{ProcessRunner, args};
use super::select::{IMAGE_LABEL, ext_from_url, post_title, safe_url, short_side};
use super::{ExtractError, ExtractErrorKind, Extractor, Limits};
use crate::model::{Compat, Format, MediaInfo, MediaItem, MediaKind, Remote, Source};
use crate::platform::{NormalizedUrl, Platform};

const TIKTOK_REFERER: &str = "https://www.tiktok.com/";

pub struct GalleryDl {
    program: PathBuf,
    proxy: Option<String>,
    runner: Arc<ProcessRunner>,
    limits: Limits,
}

impl GalleryDl {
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

pub fn command_args(url: &NormalizedUrl, proxy: Option<&str>) -> Vec<String> {
    let mut list = args(["--config-ignore", "-j", "--http-timeout", "10"]);
    if let Some(proxy) = proxy {
        list.extend(args(["--proxy", proxy]));
    }
    list.extend(args(["--", url.as_str()]));
    list
}

impl Extractor for GalleryDl {
    async fn extract(&self, url: &NormalizedUrl) -> Result<MediaInfo, ExtractError> {
        let output = self
            .runner
            .run(&self.program, &command_args(url, self.proxy.as_deref()))
            .await?;
        match parse(&output.stdout, url.platform(), &self.limits) {
            // Nothing in stdout: the reason, if any, is on stderr.
            Err(e) if e.kind == ExtractErrorKind::NoMedia && !output.stderr.trim().is_empty() => {
                let from_stderr = ExtractError::from_tool_output(&output.stderr);
                Err(if from_stderr.kind == ExtractErrorKind::Other {
                    e
                } else {
                    from_stderr
                })
            }
            other => other,
        }
    }
}

/// Metadata fields we read (from both the post and its files).
#[derive(Debug, Default, Deserialize)]
struct Meta {
    /// A number on some sites, a string on others.
    id: Option<Value>,
    num: Option<u32>,
    extension: Option<String>,
    #[serde(rename = "type")]
    file_type: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    title: Option<String>,
    desc: Option<String>,
    post_text: Option<String>,
    /// X: the post's text.
    content: Option<String>,
    /// A name on most sites; on X an object (`{"name": "someone", …}`).
    user: Option<Value>,
    username: Option<String>,
    /// X: the post's author, an object like `user`.
    author: Option<Value>,
    /// X: the post id (X files have no `id`).
    tweet_id: Option<Value>,
}

impl Meta {
    fn id_string(&self) -> Option<String> {
        self.id
            .as_ref()
            .or(self.tweet_id.as_ref())
            .and_then(value_string)
    }

    fn text(&self) -> Option<String> {
        post_title(
            self.desc
                .as_deref()
                .or(self.post_text.as_deref())
                .or(self.content.as_deref()),
            self.title.as_deref(),
        )
    }

    fn author_name(&self) -> Option<String> {
        self.username
            .clone()
            .or_else(|| self.author.as_ref().and_then(name_of))
            .or_else(|| self.user.as_ref().and_then(name_of))
    }
}

/// `"abc"` → abc, `123` → 123.
fn value_string(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// A user given as a plain name, or as an object with a `name`.
fn name_of(user: &Value) -> Option<String> {
    match user {
        Value::Object(fields) => fields
            .get("name")
            .and_then(Value::as_str)
            .map(str::to_string),
        other => value_string(other),
    }
}

/// Parse gallery-dl's `-j` output.
pub fn parse(json: &[u8], platform: Platform, _limits: &Limits) -> Result<MediaInfo, ExtractError> {
    let messages: Vec<Value> = serde_json::from_slice(json).map_err(|e| {
        ExtractError::new(ExtractErrorKind::Other, format!("bad gallery-dl JSON: {e}"))
    })?;

    let mut post: Option<Meta> = None;
    let mut files: Vec<(Url, Meta)> = Vec::new();
    for message in &messages {
        let Some(parts) = message.as_array() else {
            continue;
        };
        match parts.first().and_then(Value::as_i64) {
            Some(2) => post = parts.get(1).and_then(|m| Meta::deserialize(m).ok()),
            Some(3) => {
                let url = parts.get(1).and_then(Value::as_str).and_then(safe_url);
                let meta = parts.get(2).and_then(|m| Meta::deserialize(m).ok());
                if let (Some(url), Some(meta)) = (url, meta) {
                    files.push((url, meta));
                }
            }
            Some(-1) => {
                let message = parts
                    .get(1)
                    .and_then(|e| e.get("message"))
                    .and_then(Value::as_str)
                    .unwrap_or("unknown gallery-dl error");
                return Err(ExtractError::from_tool_output(message));
            }
            _ => {} // other message types (queue, version…) are not used
        }
    }
    if files.is_empty() {
        return Err(ExtractError::new(
            ExtractErrorKind::NoMedia,
            "gallery-dl found no files",
        ));
    }

    // Photos in post order, the music (TikTok, num 0) last.
    files.sort_by_key(|(url, meta)| (kind_of(url, meta) == MediaKind::Audio, meta.num));

    let first = &files[0].1;
    let info_meta = post.as_ref().unwrap_or(first);
    let headers = match platform {
        Platform::TikTok => vec![("Referer".to_string(), TIKTOK_REFERER.to_string())],
        _ => Vec::new(),
    };

    let items = files
        .iter()
        .enumerate()
        .map(|(index, (url, meta))| file_item(index, url, meta, &headers))
        .collect();

    Ok(MediaInfo {
        platform,
        id: info_meta
            .id_string()
            .or_else(|| first.id_string())
            .unwrap_or_default(),
        title: info_meta.text().or_else(|| first.text()),
        author: info_meta.author_name().or_else(|| first.author_name()),
        duration: None,
        items,
    })
}

fn kind_of(url: &Url, meta: &Meta) -> MediaKind {
    let ext = file_ext(url, meta);
    match meta.file_type.as_deref() {
        Some("audio") => MediaKind::Audio,
        Some("video") => MediaKind::Video,
        _ if matches!(ext.as_str(), "mp3" | "m4a") => MediaKind::Audio,
        _ if matches!(ext.as_str(), "mp4" | "mov" | "webm") => MediaKind::Video,
        _ => MediaKind::Image,
    }
}

fn file_ext(url: &Url, meta: &Meta) -> String {
    match meta.extension.as_deref().map(str::to_ascii_lowercase) {
        Some(ext) if ext == "jpeg" => "jpg".to_string(),
        Some(ext) if !ext.is_empty() => ext,
        _ => ext_from_url(url).unwrap_or_else(|| "jpg".to_string()),
    }
}

fn file_item(index: usize, url: &Url, meta: &Meta, headers: &[(String, String)]) -> MediaItem {
    let kind = kind_of(url, meta);
    let ext = file_ext(url, meta);
    let remote = Remote {
        url: url.clone(),
        headers: headers.to_vec(),
    };
    let label = match kind {
        MediaKind::Image => IMAGE_LABEL.to_string(),
        MediaKind::Audio | MediaKind::Video => ext.to_ascii_uppercase(),
    };
    MediaItem {
        index,
        kind,
        thumbnail: (kind == MediaKind::Image).then(|| remote.clone()),
        formats: vec![Format {
            label,
            ext,
            resolution: short_side(meta.width, meta.height),
            filesize: None,
            has_audio: kind != MediaKind::Image,
            compat: Compat::Universal,
            source: Source::Direct(remote),
        }],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::normalize;

    #[test]
    fn command_line() {
        let url = normalize("https://www.tiktok.com/@u/photo/1").unwrap();
        assert_eq!(
            command_args(&url, None),
            [
                "--config-ignore",
                "-j",
                "--http-timeout",
                "10",
                "--",
                "https://www.tiktok.com/@u/photo/1"
            ]
        );
    }

    #[test]
    fn error_message_is_classified() {
        let json = br#"[[-1, {"error": "HttpError", "message": "'401 Unauthorized' for 'https://www.instagram.com/api/v1/media/1/info/'"}]]"#;
        let err = parse(json, Platform::Instagram, &Limits::default()).unwrap_err();
        assert_eq!(err.kind, ExtractErrorKind::LoginRequired);
    }

    #[test]
    fn empty_list_is_no_media() {
        let err = parse(b"[]", Platform::TikTok, &Limits::default()).unwrap_err();
        assert_eq!(err.kind, ExtractErrorKind::NoMedia);
    }

    #[test]
    fn unsafe_file_urls_are_skipped() {
        let json = br#"[[3, "http://169.254.169.254/latest", {"extension": "jpg"}]]"#;
        let err = parse(json, Platform::Facebook, &Limits::default()).unwrap_err();
        assert_eq!(err.kind, ExtractErrorKind::NoMedia);
    }
}
