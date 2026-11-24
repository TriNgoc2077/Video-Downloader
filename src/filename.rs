//! File names for downloads, and the `Content-Disposition` header that
//! carries them.
//!
//! Titles come from posts, so **anyone can choose them**. A title can contain
//! `../`, line breaks (header injection), quotes, or the invisible
//! "right-to-left override" character that makes `…gpj.exe` *display* as
//! `…exe.jpg`. Everything here assumes the worst.

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};

use crate::model::{Format, MediaInfo, MediaItem, MediaKind};

/// Phones allow 255 **bytes** per file name; a Vietnamese letter or an emoji
/// takes 2–4 bytes. Keep the name part well under that.
pub const MAX_STEM_BYTES: usize = 150;

/// Characters not allowed in file names on Windows/Android/iOS (plus path separators).
const FORBIDDEN: &[char] = &['/', '\\', ':', '*', '?', '"', '<', '>', '|'];

/// Characters that RFC 5987 lets through unencoded in `filename*`
/// ("attr-char"); everything else becomes `%XX`.
const ATTR_CHAR_ESCAPES: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'!')
    .remove(b'#')
    .remove(b'$')
    .remove(b'&')
    .remove(b'+')
    .remove(b'-')
    .remove(b'.')
    .remove(b'^')
    .remove(b'_')
    .remove(b'`')
    .remove(b'|')
    .remove(b'~');

/// Name for one download, e.g.
/// - `Sample description - HD.mp4` (one video)
/// - `Ảnh mẫu tiếng Việt 🌸 #test - 03.jpg` (3rd photo of a post)
pub fn download_name(info: &MediaInfo, item: &MediaItem, format: &Format) -> String {
    let mut suffix = String::new();
    if info.items.len() > 1 {
        suffix.push_str(&format!(" - {:02}", item.index + 1));
    }
    if item.kind == MediaKind::Video {
        suffix.push_str(" - ");
        suffix.push_str(&clean(&format.label));
    }
    format!("{}{suffix}.{}", stem(info), clean_ext(&format.ext))
}

/// Name for the "download all" ZIP: `<post title>.zip`.
pub fn zip_name(info: &MediaInfo) -> String {
    format!("{}.zip", stem(info))
}

/// The post's title, cleaned and shortened; or `pastego_<platform>_<id>`.
fn stem(info: &MediaInfo) -> String {
    let fallback = || {
        let platform = serde_json::to_value(info.platform)
            .ok()
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_default();
        clean(&format!("pastego_{platform}_{}", info.id))
    };
    let title = info.title.as_deref().map(clean).unwrap_or_default();
    let stem = if title.is_empty() { fallback() } else { title };
    let stem = truncate_bytes(&stem, MAX_STEM_BYTES).trim_end_matches(['.', ' ']);
    if stem.is_empty() {
        "pastego".to_string()
    } else {
        stem.to_string()
    }
}

/// Make arbitrary text safe as (part of) a file name.
pub fn clean(text: &str) -> String {
    let replaced: String = text
        .chars()
        .filter(|c| !is_invisible_format_char(*c))
        .map(|c| {
            if c.is_whitespace() || FORBIDDEN.contains(&c) {
                ' '
            } else {
                c
            }
        })
        .filter(|c| !c.is_control())
        .collect();
    // Collapse runs of spaces, then drop leading/trailing dots and spaces
    // ("../../x" -> "x", ".hidden" -> "hidden").
    let collapsed = replaced.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed.trim_matches(['.', ' ']).to_string()
}

/// Zero-width and text-direction characters: invisible, but can make a name
/// look like something else.
fn is_invisible_format_char(c: char) -> bool {
    matches!(c,
        '\u{00AD}'                // soft hyphen
        | '\u{061C}'              // Arabic letter mark
        | '\u{200B}'..='\u{200F}' // zero-width space/joiners, LTR/RTL marks
        | '\u{202A}'..='\u{202E}' // bidi embeddings and overrides
        | '\u{2060}'..='\u{2069}' // word joiner, bidi isolates
        | '\u{FEFF}'              // byte order mark
    )
}

/// Extensions come from our own `Format.ext`, but stay defensive anyway.
fn clean_ext(ext: &str) -> String {
    let ext: String = ext
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(5)
        .collect::<String>()
        .to_ascii_lowercase();
    if ext.is_empty() {
        "bin".to_string()
    } else {
        ext
    }
}

/// At most `max` bytes, cut on a character boundary (never inside a letter).
fn truncate_bytes(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// `attachment; filename="ascii.mp4"; filename*=UTF-8''%E1%BA%A2nh.mp4`
///
/// Modern browsers use `filename*` (full UTF-8); `filename` is an ASCII-only
/// fallback for old clients.
pub fn content_disposition(name: &str) -> String {
    format!(
        "attachment; filename=\"{}\"; filename*=UTF-8''{}",
        ascii_fallback(name),
        utf8_percent_encode(name, ATTR_CHAR_ESCAPES)
    )
}

/// Keep `[A-Za-z0-9 ._()-]`, turn everything else into `_` (one `_` per run).
fn ascii_fallback(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() || matches!(c, ' ' | '.' | '_' | '(' | ')' | '-') {
            out.push(c);
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    let (stem, ext) = out.rsplit_once('.').unwrap_or((out.as_str(), ""));
    let has_text = stem.chars().any(|c| c.is_ascii_alphanumeric());
    match (has_text, ext.is_empty()) {
        (true, _) => out,
        (false, true) => "pastego".to_string(),
        (false, false) => format!("pastego.{ext}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extractor::fake::sample_info;
    use crate::platform::Platform;
    use axum::http::HeaderValue;

    fn video_name(title: Option<&str>) -> String {
        let mut info = sample_info(Platform::TikTok);
        info.title = title.map(str::to_string);
        let item = &info.items[0];
        download_name(&info, item, &item.formats[0])
    }

    #[test]
    fn names_for_videos_photos_and_zips() {
        assert_eq!(video_name(Some("Sample video")), "Sample video - 720p.mp4");
        assert_eq!(video_name(None), "pastego_tiktok_sample - 720p.mp4");

        let mut info = sample_info(Platform::Instagram);
        info.title = Some("Ảnh mẫu tiếng Việt 🌸 #test".into());
        let mut photo = info.items[0].clone();
        photo.kind = MediaKind::Image;
        photo.index = 2;
        photo.formats[0].ext = "jpg".into();
        info.items.extend([photo.clone(), photo.clone()]);
        assert_eq!(
            download_name(&info, &photo, &photo.formats[0]),
            "Ảnh mẫu tiếng Việt 🌸 #test - 03.jpg"
        );
        assert_eq!(zip_name(&info), "Ảnh mẫu tiếng Việt 🌸 #test.zip");
    }

    #[test]
    fn hostile_titles_are_neutralised() {
        let cases = [
            ("../../etc/passwd", "etc passwd - 720p.mp4"),
            ("a\r\nSet-Cookie: x=1", "a Set-Cookie x=1 - 720p.mp4"),
            ("say \"hi\" <b>", "say hi b - 720p.mp4"),
            ("photo\u{202E}gpj.exe", "photogpj.exe - 720p.mp4"),
            ("zero\u{200B}width", "zerowidth - 720p.mp4"),
            ("...", "pastego_tiktok_sample - 720p.mp4"),
            ("evil.exe", "evil.exe - 720p.mp4"), // the real extension always comes last
        ];
        for (title, expected) in cases {
            assert_eq!(video_name(Some(title)), expected, "title {title:?}");
        }
    }

    #[test]
    fn long_titles_are_cut_by_bytes() {
        for title in ["a".repeat(500), "ệ".repeat(500), "🌸".repeat(500)] {
            let name = video_name(Some(&title));
            assert!(name.len() <= 255, "{} bytes", name.len());
            assert!(name.ends_with(" - 720p.mp4"));
        }
    }

    #[test]
    fn content_disposition_is_a_valid_header() {
        let titles = [
            "Ảnh mẫu tiếng Việt 🌸 #test",
            "a\r\nSet-Cookie: x=1",
            "quote\" and 'apostrophe' 100% (1)",
            "../../x",
            "photo\u{202E}gpj.exe",
            &"ệ".repeat(500),
        ];
        for title in titles {
            let header = content_disposition(&video_name(Some(title)));
            assert!(HeaderValue::from_str(&header).is_ok(), "{header}");
            assert!(header.is_ascii(), "{header}");
        }
    }

    #[test]
    fn content_disposition_encoding() {
        assert_eq!(
            content_disposition("Ảnh 1.jpg"),
            "attachment; filename=\"_nh 1.jpg\"; filename*=UTF-8''%E1%BA%A2nh%201.jpg"
        );
        assert_eq!(
            content_disposition("🌸.mp4"),
            "attachment; filename=\"pastego.mp4\"; filename*=UTF-8''%F0%9F%8C%B8.mp4"
        );
        assert_eq!(
            content_disposition("it's (1)*.mp4"),
            "attachment; filename=\"it_s (1)_.mp4\"; filename*=UTF-8''it%27s%20%281%29%2A.mp4"
        );
    }
}
