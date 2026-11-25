//! `platform::extract_url`: find the link in a pasted message (M11).
//!
//! Each case says which link of the text should be taken; the expected
//! result is that link after `normalize`, so these tests check *finding*
//! the link, not the clean-up rules (those live in `platform_test.rs`).

use pastego::error::ErrorCode;
use pastego::platform::{MAX_MESSAGE_LEN, extract_url, normalize};

/// (pasted text, the link in it that must be taken)
const FOUND: &[(&str, &str)] = &[
    // Bare links behave exactly as before.
    (
        "https://www.tiktok.com/@u/video/1",
        "https://www.tiktok.com/@u/video/1",
    ),
    (
        "  https://vt.tiktok.com/ZSa1b2/  ",
        "https://vt.tiktok.com/ZSa1b2/",
    ),
    // Links in Vietnamese sentences.
    (
        "xem này https://vt.tiktok.com/ZSa1b2/ hài quá 😂",
        "https://vt.tiktok.com/ZSa1b2/",
    ),
    (
        "coi nè vt.tiktok.com/ZSa1b2/ đỉnh thật",
        "vt.tiktok.com/ZSa1b2/",
    ),
    (
        "Link nè: https://www.facebook.com/watch?v=123.",
        "https://www.facebook.com/watch?v=123",
    ),
    (
        "https://www.tiktok.com/@a/video/9, xem đi",
        "https://www.tiktok.com/@a/video/9",
    ),
    (
        "Chị ơi\nhttps://www.tiktok.com/@a/video/9\ncảm ơn chị",
        "https://www.tiktok.com/@a/video/9",
    ),
    ("fb.watch/abcDEF/ coi thử", "fb.watch/abcDEF/"),
    // Punctuation and brackets around the link.
    (
        "(https://www.instagram.com/p/XYZ/)",
        "https://www.instagram.com/p/XYZ/",
    ),
    (
        "[https://www.instagram.com/p/XYZ/]",
        "https://www.instagram.com/p/XYZ/",
    ),
    (
        "\"https://www.instagram.com/reel/ABC/\"",
        "https://www.instagram.com/reel/ABC/",
    ),
    (
        "'https://www.instagram.com/reel/ABC/'!!",
        "https://www.instagram.com/reel/ABC/",
    ),
    (
        "Xem: <https://www.tiktok.com/@a/video/1>",
        "https://www.tiktok.com/@a/video/1",
    ),
    (
        "hay quá https://www.tiktok.com/@a/video/1?!",
        "https://www.tiktok.com/@a/video/1",
    ),
    // Stuck to text or emoji.
    (
        "https://vt.tiktok.com/ZS1/😂😂",
        "https://vt.tiktok.com/ZS1/",
    ),
    (
        "linkđây:https://vt.tiktok.com/ZS1/",
        "https://vt.tiktok.com/ZS1/",
    ),
    (
        "xemhttps://vt.tiktok.com/ZS1/",
        "https://vt.tiktok.com/ZS1/",
    ),
    (
        "👉https://www.instagram.com/reel/ABC/👈",
        "https://www.instagram.com/reel/ABC/",
    ),
    // Real share texts.
    (
        "Check out Dũng's video! #TikTok https://vt.tiktok.com/ZSabc/",
        "https://vt.tiktok.com/ZSabc/",
    ),
    (
        "https://www.instagram.com/reel/DAbc123/?igsh=MWx3b2 xem cái này",
        "https://www.instagram.com/reel/DAbc123/?igsh=MWx3b2",
    ),
    (
        "Bài này hay https://m.facebook.com/story.php?story_fbid=1&id=2&mibextid=Nif5oz",
        "https://m.facebook.com/story.php?story_fbid=1&id=2&mibextid=Nif5oz",
    ),
    (
        "HTTPS://WWW.TIKTOK.COM/@a/video/1 nè",
        "HTTPS://WWW.TIKTOK.COM/@a/video/1",
    ),
    // Several links: other sites are skipped, then the first supported wins.
    (
        "https://youtube.com/watch?v=1 và https://www.instagram.com/reel/ABC/",
        "https://www.instagram.com/reel/ABC/",
    ),
    (
        "https://www.tiktok.com/@a/video/1 https://www.instagram.com/p/X/",
        "https://www.tiktok.com/@a/video/1",
    ),
    (
        "đọc https://tiktok.com.evil.example/x rồi xem https://www.tiktok.com/@a/video/2",
        "https://www.tiktok.com/@a/video/2",
    ),
];

#[test]
fn finds_the_right_link() {
    for (text, link) in FOUND {
        let expected = normalize(link).unwrap_or_else(|e| panic!("bad case {link:?}: {e:?}"));
        match extract_url(text) {
            Ok(found) => assert_eq!(found, expected, "in {text:?}"),
            Err(e) => panic!("no link found in {text:?}: {e:?}"),
        }
    }
}

/// (text, expected error code)
const NOT_FOUND: &[(&str, ErrorCode)] = &[
    ("hôm nay trời đẹp quá", ErrorCode::NoLinkFound),
    (
        "xem https://youtube.com/watch?v=1 nhé",
        ErrorCode::NoLinkFound,
    ),
    (
        "lừa đảo https://tiktok.com.evil.example/x đấy",
        ErrorCode::NoLinkFound,
    ),
    (
        "https://l.facebook.com/l.php?u=https%3A%2F%2Fevil.example và gì đó",
        ErrorCode::NoLinkFound,
    ),
    ("v.v. và vân vân...", ErrorCode::NoLinkFound),
    // A single "word" keeps the answer `normalize` gives (Phase 1 behaviour).
    (
        "https://www.youtube.com/watch?v=1",
        ErrorCode::UnsupportedPlatform,
    ),
    ("   ", ErrorCode::InvalidUrl),
    ("", ErrorCode::InvalidUrl),
    ("ftp://www.tiktok.com/@a/video/1", ErrorCode::InvalidUrl),
];

#[test]
fn reports_why_nothing_was_found() {
    for (text, code) in NOT_FOUND {
        let err = extract_url(text).expect_err(text);
        assert_eq!(err.code, *code, "for {text:?}");
    }
}

#[test]
fn only_the_first_part_of_a_huge_text_is_searched() {
    let link = "https://www.tiktok.com/@a/video/1";
    let early = format!("{link} {}", "chữ ".repeat(5000));
    assert_eq!(extract_url(&early).unwrap(), normalize(link).unwrap());

    let late = format!("{}{link}", "a ".repeat(MAX_MESSAGE_LEN));
    assert_eq!(extract_url(&late).unwrap_err().code, ErrorCode::NoLinkFound);
}

#[test]
fn cutting_inside_a_multibyte_character_does_not_panic() {
    // "ệ" is 3 bytes: MAX_MESSAGE_LEN falls inside one of them.
    let text = "ệ".repeat(MAX_MESSAGE_LEN / 3 + 10);
    assert!(extract_url(&text).is_err());
    let text = format!("x{}", "ệ".repeat(MAX_MESSAGE_LEN / 3 + 10));
    assert!(extract_url(&text).is_err());
}
