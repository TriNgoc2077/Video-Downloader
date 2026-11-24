//! The real yt-dlp / gallery-dl on the 6 Phase 0 samples. Needs Internet and
//! `scripts/dev-setup.sh`. Run with:
//!
//!     cargo test --test extractor_live_test -- --ignored --test-threads 1
//!
//! Samples can expire or get deleted; replace them with any public post of the
//! same type (spikes/phase0/samples.txt).

use pastego::config::Config;
use pastego::extractor::{Extractor, Router};
use pastego::model::{MediaInfo, MediaKind};
use pastego::platform::{self, HttpRedirects, REDIRECT_TIMEOUT};

async fn extract(link: &str) -> MediaInfo {
    dotenvy::dotenv().ok(); // YTDLP_PATH / GALLERYDL_PATH from .env
    let config = Config::from_env().unwrap();
    let redirects = HttpRedirects::new(REDIRECT_TIMEOUT).unwrap();
    let url = platform::resolve(link, &redirects).await.unwrap();
    Router::from_config(&config)
        .extract(&url)
        .await
        .unwrap_or_else(|e| panic!("{link}: {e}"))
}

fn kinds(info: &MediaInfo) -> Vec<MediaKind> {
    info.items.iter().map(|i| i.kind).collect()
}

#[tokio::test]
#[ignore = "needs Internet"]
async fn tiktok_video() {
    let info = extract("https://www.tiktok.com/@dung.mat_ket_noi/video/7658861391901740308").await;
    assert_eq!(kinds(&info), [MediaKind::Video]);
    assert!(
        info.items[0].formats.len() >= 2,
        "{:#?}",
        info.items[0].formats
    );
}

#[tokio::test]
#[ignore = "needs Internet"]
async fn tiktok_photo_via_short_link() {
    let info = extract("https://vt.tiktok.com/ZSs8yMCkY/").await;
    assert!(info.items.len() > 1);
    assert_eq!(info.items.last().unwrap().kind, MediaKind::Audio);
}

#[tokio::test]
#[ignore = "needs Internet"]
async fn instagram_reel() {
    let info = extract("https://www.instagram.com/reel/Dfre2NUSl2m/").await;
    assert_eq!(kinds(&info), [MediaKind::Video]);
    assert!(info.items[0].formats.len() >= 2);
}

#[tokio::test]
#[ignore = "needs Internet"]
async fn instagram_carousel() {
    let info = extract("https://www.instagram.com/p/DdYNUq4Fobo/").await;
    assert_eq!(info.items.len(), 6);
    assert!(info.items.iter().all(|i| i.kind == MediaKind::Image));
}

#[tokio::test]
#[ignore = "needs Internet"]
async fn facebook_reel() {
    let info = extract("https://www.facebook.com/reel/873327428427497/").await;
    assert_eq!(kinds(&info), [MediaKind::Video]);
    assert!(info.items[0].formats.len() >= 2);
}

#[tokio::test]
#[ignore = "needs Internet"]
async fn facebook_photo_post_falls_back_to_gallery_dl() {
    let info = extract("https://www.facebook.com/100027667585148/posts/2125083911757174/").await;
    assert_eq!(kinds(&info), [MediaKind::Image]);
}
