//! Format selection on the 6 Phase 0 samples (cleaned copies in tests/fixtures/),
//! YouTube (M30) and X (M31). The X fixtures are built by hand from yt-dlp /
//! gallery-dl source code: X could not be reached from the dev machine.
//! Expected results: phase-0-summary §3 and system-design §9.

use pastego::extractor::{ExtractErrorKind, Limits, gallerydl, ytdlp};
use pastego::model::{Compat, Format, MediaInfo, MediaKind, Source};
use pastego::platform::Platform;

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!("tests/fixtures/{name}")).expect("fixture exists")
}

fn from_ytdlp(name: &str, platform: Platform) -> MediaInfo {
    ytdlp::parse(&fixture(name), platform, &Limits::default()).expect("parses")
}

fn from_gallerydl(name: &str, platform: Platform) -> MediaInfo {
    gallerydl::parse(&fixture(name), platform, &Limits::default()).expect("parses")
}

fn labels(formats: &[Format]) -> Vec<&str> {
    formats.iter().map(|f| f.label.as_str()).collect()
}

fn direct(format: &Format) -> &pastego::model::Remote {
    match &format.source {
        Source::Direct(remote) => remote,
        Source::Muxed { .. } => panic!("expected a direct source, got {:?}", format.source),
    }
}

/// Every item's first option must play everywhere (M7's ZIP relies on it).
fn assert_safe_defaults(info: &MediaInfo) {
    for item in &info.items {
        let first = &item.formats[0];
        assert_eq!(first.compat, Compat::Universal, "item {}", item.index);
        assert!(
            matches!(first.source, Source::Direct(_)),
            "item {}",
            item.index
        );
    }
}

#[test]
fn tiktok_video_offers_h264_then_h265() {
    let info = from_ytdlp("tt_video.ytdlp.json", Platform::TikTok);
    assert_eq!(info.id, "7658861391901740308");
    assert_eq!(info.items.len(), 1);
    let item = &info.items[0];
    assert_eq!(item.kind, MediaKind::Video);
    assert_eq!(labels(&item.formats), ["540p", "1080p"]);
    assert_safe_defaults(&info);

    let h264 = &item.formats[0];
    assert_eq!(h264.resolution, Some(576)); // 576×1024 is called "540p"
    assert_eq!(h264.filesize, Some(2_521_170));
    let h265 = &item.formats[1];
    assert_eq!(h265.compat, Compat::Limited);
    assert_eq!(h265.resolution, Some(1080));

    // CDN needs Referer + Cookie; the quotes around tt_chain_token are gone.
    let headers = &direct(h264).headers;
    let header = |name: &str| {
        headers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    };
    assert_eq!(
        header("Referer"),
        Some("https://www.tiktok.com/@dung.mat_ket_noi/video/7658861391901740308")
    );
    assert_eq!(
        header("Cookie"),
        Some(
            "ttwid=fake-ttwid; tt_csrf_token=fake-tt_csrf_token; tt_chain_token=fake-tt_chain_token"
        )
    );
    assert!(header("Accept").is_none(), "unneeded headers are dropped");
}

#[test]
fn tiktok_watermarked_download_is_never_offered() {
    let raw: serde_json::Value = serde_json::from_slice(&fixture("tt_video.ytdlp.json")).unwrap();
    let watermarked_url = raw["formats"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["format_id"] == "download")
        .unwrap()["url"]
        .as_str()
        .unwrap()
        .to_string();

    let info = from_ytdlp("tt_video.ytdlp.json", Platform::TikTok);
    for format in &info.items[0].formats {
        assert_ne!(direct(format).url.as_str(), watermarked_url);
    }
}

#[test]
fn instagram_reel_offers_progressive_then_joined_1080p() {
    let info = from_ytdlp("ig_reel.ytdlp.json", Platform::Instagram);
    let item = &info.items[0];
    // The three identical progressive formats (1/2/3) became one "HD".
    assert_eq!(labels(&item.formats), ["HD", "1080p"]);
    assert_safe_defaults(&info);

    let hd = &item.formats[0];
    assert_eq!(hd.resolution, None); // Instagram does not say
    let joined = &item.formats[1];
    assert_eq!(joined.compat, Compat::Limited); // VP9
    assert_eq!(joined.ext, "mp4");
    match &joined.source {
        Source::Muxed { video, audio } => assert_ne!(video.url, audio.url),
        other => panic!("expected muxed, got {other:?}"),
    }
}

#[test]
fn facebook_reel_offers_hd_joined_1440p_and_sd() {
    let info = from_ytdlp("fb_reel.ytdlp.json", Platform::Facebook);
    let item = &info.items[0];
    assert_eq!(labels(&item.formats), ["HD", "1440p", "SD"]);
    assert_safe_defaults(&info);
    assert!(matches!(item.formats[1].source, Source::Muxed { .. }));
    assert_eq!(item.formats[1].compat, Compat::Limited); // AV1
    assert_eq!(info.duration, Some(241.162));
    // Facebook titles are full of view counts; the description is used instead.
    assert_eq!(info.title.as_deref(), Some("Sample description"));
}

#[test]
fn instagram_carousel_gives_six_original_images() {
    let info = from_ytdlp("ig_post.ytdlp.json", Platform::Instagram);
    assert_eq!(info.id, "DdYNUq4Fobo");
    assert_eq!(info.items.len(), 6);
    assert_safe_defaults(&info);

    let raw: serde_json::Value = serde_json::from_slice(&fixture("ig_post.ytdlp.json")).unwrap();
    for (item, entry) in info.items.iter().zip(raw["entries"].as_array().unwrap()) {
        assert_eq!(item.kind, MediaKind::Image);
        assert_eq!(labels(&item.formats), ["Ảnh gốc"]);
        assert_eq!(item.formats[0].ext, "jpg");
        // The original is the last thumbnail.
        let last_thumbnail = entry["thumbnails"].as_array().unwrap().last().unwrap()["url"]
            .as_str()
            .unwrap();
        assert_eq!(direct(&item.formats[0]).url.as_str(), last_thumbnail);
    }
    let indexes: Vec<usize> = info.items.iter().map(|i| i.index).collect();
    assert_eq!(indexes, [0, 1, 2, 3, 4, 5]);
}

#[test]
fn tiktok_slideshow_gives_29_images_and_the_music() {
    let info = from_gallerydl("tt_photo.gdl.json", Platform::TikTok);
    assert_eq!(info.id, "7665534225449241877");
    assert_eq!(info.items.len(), 30);
    assert_safe_defaults(&info);

    let (music, photos) = info.items.split_last().unwrap();
    assert!(photos.iter().all(|i| i.kind == MediaKind::Image));
    assert_eq!(photos[0].formats[0].ext, "jpg");
    assert_eq!(photos[0].formats[0].resolution, Some(736));
    assert_eq!(music.kind, MediaKind::Audio);
    assert_eq!(labels(&music.formats), ["MP3"]);
    assert_eq!(music.index, 29);
    // Non-ASCII text survives (file names in M4).
    assert_eq!(info.title.as_deref(), Some("Ảnh mẫu tiếng Việt 🌸 #test"));
}

#[test]
fn facebook_photo_post_gives_one_png() {
    let info = from_gallerydl("fb_post.gdl.json", Platform::Facebook);
    assert_eq!(info.items.len(), 1);
    assert_eq!(info.items[0].kind, MediaKind::Image);
    assert_eq!(info.items[0].formats[0].ext, "png");
    assert_eq!(info.author.as_deref(), Some("Sample User"));
}

#[test]
fn file_size_limit_drops_big_formats() {
    // 1 MB: TikTok h264 (2.5 MB) and h265 1080p (1.5 MB) are too big; h265 720p (0.8 MB) fits.
    let limits = Limits {
        max_filesize_bytes: 1_000_000,
        ..Limits::default()
    };
    let info = ytdlp::parse(&fixture("tt_video.ytdlp.json"), Platform::TikTok, &limits).unwrap();
    assert_eq!(labels(&info.items[0].formats), ["720p"]);

    let tiny = Limits {
        max_filesize_bytes: 100,
        ..Limits::default()
    };
    let err = ytdlp::parse(&fixture("tt_video.ytdlp.json"), Platform::TikTok, &tiny).unwrap_err();
    assert_eq!(err.kind, ExtractErrorKind::TooLarge);
}

#[test]
fn duration_limit() {
    let limits = Limits {
        max_duration_secs: 60,
        ..Limits::default()
    };
    // The Facebook reel is 241 s long.
    let err =
        ytdlp::parse(&fixture("fb_reel.ytdlp.json"), Platform::Facebook, &limits).unwrap_err();
    assert_eq!(err.kind, ExtractErrorKind::TooLong);
}

fn muxed(format: &Format) -> (&pastego::model::Remote, &pastego::model::Remote) {
    match &format.source {
        Source::Muxed { video, audio } => (video, audio),
        other => panic!("expected muxed, got {other:?}"),
    }
}

/// The URL of the format with this id in a fixture.
fn fixture_url(name: &str, format_id: &str) -> String {
    let raw: serde_json::Value = serde_json::from_slice(&fixture(name)).unwrap();
    raw["formats"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["format_id"] == format_id)
        .unwrap_or_else(|| panic!("no format {format_id}"))["url"]
        .as_str()
        .unwrap()
        .to_string()
}

/// YouTube's only file with picture and sound together is 360p (format 18),
/// too small to offer: both options are joined by ffmpeg, h264 (plays
/// everywhere) in 1080p and 720p.
#[test]
fn youtube_short_offers_joined_h264_1080p_and_720p() {
    let name = "yt_short.ytdlp.json";
    let info = from_ytdlp(name, Platform::YouTube);
    assert_eq!(info.id, "iUhKSn4tEgk");
    assert_eq!(info.items.len(), 1);
    let item = &info.items[0];
    assert_eq!(labels(&item.formats), ["1080p", "720p"]);
    for format in &item.formats {
        assert_eq!(format.compat, Compat::Universal, "{}", format.label);
        assert_eq!(format.ext, "mp4");
        assert!(format.has_audio);
    }
    let (video, audio) = muxed(&item.formats[0]);
    assert_eq!(video.url.as_str(), fixture_url(name, "137")); // h264 1080p
    // The original Vietnamese sound (140-2, same as 140-3): not YouTube's
    // AI-dubbed English tracks (140-0, 140-1, even the one marked "default"),
    // and not the DRC copy of the original (140-drc).
    let original = fixture_url(name, "140-2");
    assert_eq!(audio.url.as_str(), original);
    let (video, audio) = muxed(&item.formats[1]);
    assert_eq!(video.url.as_str(), fixture_url(name, "136")); // h264 720p
    assert_eq!(audio.url.as_str(), original);
    assert_eq!(
        item.formats[0].filesize,
        Some(15_248_441 + 1_037_197),
        "video + audio"
    );
    assert!(item.thumbnail.is_some());
}

/// YouTube: 3 minutes at most (Shorts), whatever the global limit says.
#[test]
fn youtube_longer_than_three_minutes_is_too_long() {
    let mut raw: serde_json::Value =
        serde_json::from_slice(&fixture("yt_short.ytdlp.json")).unwrap();
    raw["duration"] = 181.into();
    let json = serde_json::to_vec(&raw).unwrap();
    let err = ytdlp::parse(&json, Platform::YouTube, &Limits::default()).unwrap_err();
    assert_eq!(err.kind, ExtractErrorKind::TooLong);

    raw["duration"] = 180.into();
    let json = serde_json::to_vec(&raw).unwrap();
    assert!(ytdlp::parse(&json, Platform::YouTube, &Limits::default()).is_ok());
}

#[test]
fn broken_json_is_an_error_not_a_panic() {
    let err = ytdlp::parse(b"{not json", Platform::TikTok, &Limits::default()).unwrap_err();
    assert_eq!(err.kind, ExtractErrorKind::Other);
    let err = ytdlp::parse(b"{}", Platform::TikTok, &Limits::default()).unwrap_err();
    assert_eq!(err.kind, ExtractErrorKind::NoMedia);
}

#[test]
fn x_video_offers_mp4_sizes_largest_first() {
    let info = from_ytdlp("x_video.ytdlp.json", Platform::X);
    assert_eq!(
        info.id, "2130244242207645826",
        "the post id, not the video's"
    );
    assert_eq!(info.items.len(), 1);
    let item = &info.items[0];
    assert_eq!(item.kind, MediaKind::Video);
    // HLS (m3u8) is skipped; the 4 MP4 files, at most 3 offered.
    assert_eq!(labels(&item.formats), ["1080p", "720p", "480p"]);
    assert_safe_defaults(&info);
    for format in &item.formats {
        assert!(direct(format).url.as_str().ends_with(".mp4"));
        assert!(format.has_audio);
    }
    let thumb = item.thumbnail.as_ref().unwrap();
    assert!(thumb.url.as_str().contains("name=orig"));
}

#[test]
fn x_post_linking_elsewhere_is_not_taken() {
    // A post with no video but a YouTube link: yt-dlp follows the link.
    let mut json: serde_json::Value =
        serde_json::from_slice(&fixture("x_video.ytdlp.json")).unwrap();
    json["extractor_key"] = "Youtube".into();
    let bytes = serde_json::to_vec(&json).unwrap();
    let err = ytdlp::parse(&bytes, Platform::X, &Limits::default()).unwrap_err();
    assert_eq!(err.kind, ExtractErrorKind::Unsupported);
    // Other platforms do not check it.
    assert!(ytdlp::parse(&bytes, Platform::Facebook, &Limits::default()).is_ok());
}

#[test]
fn x_photo_post_gives_original_images() {
    let info = from_gallerydl("x_photos.gdl.json", Platform::X);
    assert_eq!(info.id, "2130244242207645826");
    assert_eq!(info.author.as_deref(), Some("sample_user"));
    assert_eq!(info.title.as_deref(), Some("Sample post text"));
    assert_eq!(info.items.len(), 2);
    for item in &info.items {
        assert_eq!(item.kind, MediaKind::Image);
        let format = &item.formats[0];
        assert_eq!(format.ext, "jpg");
        assert!(direct(format).url.as_str().ends_with("name=orig"));
    }
    assert_eq!(info.items[1].formats[0].resolution, Some(1536));
}
