//! How long are real download tokens?
//!
//! The measurement uses the raw Phase 0 output (real CDN URLs, 466–1203
//! characters). It is gitignored, so that test is `#[ignore]`:
//!
//!     cargo test --test token_size_test -- --ignored --nocapture
//!
//! The offline test checks a worst case with random (= incompressible) URLs.

use std::path::Path;

use pastego::extractor::{Limits, gallerydl, ytdlp};
use pastego::model::{MediaInfo, Remote, Source};
use pastego::platform::Platform;
use pastego::token::{Job, MAX_TOKEN_LEN, TokenKey, Tokens, ZipEntry};
use url::Url;

const RAW: &str = "spikes/phase0/out/verify";

fn tokens() -> Tokens {
    Tokens::new(&TokenKey::random(), None)
}

fn file_job(info: &MediaInfo, item: usize, format: usize) -> Job {
    let item = &info.items[item];
    Job::File {
        source: item.formats[format].source.clone(),
        filename: pastego::filename::download_name(info, item, &item.formats[format]),
        kind: item.kind,
    }
}

fn zip_job(info: &MediaInfo) -> Job {
    Job::Zip {
        filename: pastego::filename::zip_name(info),
        entries: info
            .items
            .iter()
            .map(|item| match &item.formats[0].source {
                Source::Direct(remote) => ZipEntry {
                    name: format!("{:02}.{}", item.index + 1, item.formats[0].ext),
                    remote: remote.clone(),
                },
                Source::Muxed { .. } => panic!("ZIP entries are plain files"),
            })
            .collect(),
    }
}

#[test]
#[ignore = "needs the gitignored Phase 0 output"]
fn measure_real_token_lengths() {
    let read = |name: &str| std::fs::read(Path::new(RAW).join(name)).expect("Phase 0 output");
    let limits = Limits::default();
    let tt_video = ytdlp::parse(&read("tt_video.json"), Platform::TikTok, &limits).unwrap();
    let fb_reel = ytdlp::parse(&read("fb_reel.json"), Platform::Facebook, &limits).unwrap();
    let ig_reel = ytdlp::parse(&read("ig_reel.json"), Platform::Instagram, &limits).unwrap();
    let ig_post = ytdlp::parse(&read("ig_post.img.json"), Platform::Instagram, &limits).unwrap();
    let tt_photo = gallerydl::parse(&read("tt_photo.gdl.json"), Platform::TikTok, &limits).unwrap();

    let tokens = tokens();
    let cases = [
        (
            "TikTok video, h264 (URL + Referer + UA + Cookie)",
            file_job(&tt_video, 0, 0),
        ),
        ("Instagram reel, progressive", file_job(&ig_reel, 0, 0)),
        (
            "Instagram reel, muxed 1080p (2 URLs)",
            file_job(&ig_reel, 0, 1),
        ),
        (
            "Facebook reel, muxed 1440p (2 URLs)",
            file_job(&fb_reel, 0, 1),
        ),
        ("Instagram carousel ZIP, 6 photos", zip_job(&ig_post)),
        ("TikTok slideshow ZIP, 29 photos + mp3", zip_job(&tt_photo)),
    ];
    println!("\n| Token | Length (chars) |\n|---|---|");
    for (name, job) in cases {
        let token = tokens.issue(&job);
        assert!(token.len() <= MAX_TOKEN_LEN, "{name}: {}", token.len());
        assert_eq!(tokens.open(&token).unwrap(), job);
        println!("| {name} | {} |", token.len());
    }
}

/// 30 entries with random 300-character URLs: compression cannot help, and
/// the token must still fit under the limit.
#[test]
fn worst_case_zip_token_fits() {
    let mut seed: u64 = 42;
    let mut random_text = |len: usize| -> String {
        (0..len)
            .map(|_| {
                seed = seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
                alphabet[(seed >> 33) as usize % alphabet.len()] as char
            })
            .collect()
    };
    let job = Job::Zip {
        filename: "x.zip".into(),
        entries: (0..30)
            .map(|i| ZipEntry {
                name: format!("{i:02}.jpg"),
                remote: Remote {
                    url: Url::parse(&format!("https://p16.tiktokcdn.com/{}", random_text(270)))
                        .unwrap(),
                    headers: vec![("Referer".into(), "https://www.tiktok.com/".into())],
                },
            })
            .collect(),
    };
    let token = tokens().issue(&job);
    println!("worst-case ZIP token: {} chars", token.len());
    assert!(token.len() <= MAX_TOKEN_LEN, "{}", token.len());
}
