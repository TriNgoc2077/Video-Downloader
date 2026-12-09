//! Every public page of the site, in one list.
//!
//! The routes, the footer, `sitemap.xml`, the page cache and the tests all
//! read [`PAGES`]. A page added here is routed, rendered, listed in the
//! sitemap and linked from the footer; a page that is routed but missing here
//! fails the tests (`tests/seo_test.rs`).

use std::sync::LazyLock;

use crate::config::Config;
use crate::i18n::{Lang, Tr};

/// One page of the site.
#[derive(Debug)]
pub struct Page {
    /// `"/"`, `"/huong-dan-cai-dat"`, …
    pub path: &'static str,
    /// Short name: footer link, breadcrumb, `og:title` of sub-pages.
    pub name: Tr,
    /// `<title>`: at most 60 characters, unique (in each language).
    pub title: Tr,
    /// `<meta name="description">`: 70–160 characters, unique (in each language).
    pub description: Tr,
    /// In the sitemap, with canonical + Open Graph. `false` = `noindex`.
    pub indexable: bool,
    /// When the content last changed in a way worth telling search engines
    /// (`<lastmod>`, "Cập nhật lần cuối" on legal pages). `YYYY-MM-DD`.
    pub updated: &'static str,
    /// Footer group this page is linked from, if any.
    pub footer: Option<FooterGroup>,
}

/// The columns of the footer, in display order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FooterGroup {
    Platforms,
    Help,
    Legal,
}

impl FooterGroup {
    const ALL: [Self; 3] = [Self::Platforms, Self::Help, Self::Legal];

    fn title(self) -> Tr {
        let (vi, en) = match self {
            Self::Platforms => ("Tải video", "Downloads"),
            Self::Help => ("Trợ giúp", "Help"),
            Self::Legal => ("Thông tin", "About"),
        };
        Tr { vi, en }
    }
}

pub const HOME: &str = "/";
pub const INSTALL: &str = "/huong-dan-cai-dat";
pub const OFFLINE: &str = "/offline";
pub const FAQ: &str = "/cau-hoi-thuong-gap";
pub const TIKTOK: &str = "/tai-video-tiktok";
pub const INSTAGRAM: &str = "/tai-video-instagram";
pub const FACEBOOK: &str = "/tai-video-facebook";
pub const YOUTUBE: &str = "/tai-video-youtube";
pub const X: &str = "/tai-video-x";
pub const TERMS: &str = "/dieu-khoan-su-dung";
pub const PRIVACY: &str = "/chinh-sach-quyen-rieng-tu";
pub const COPYRIGHT: &str = "/ban-quyen";
pub const CONTACT: &str = "/lien-he";

pub const PAGES: &[Page] = &[
    Page {
        path: HOME,
        name: Tr {
            vi: "Trang chủ",
            en: "Home",
        },
        title: Tr {
            vi: "PasteGo: tải video TikTok, Instagram, Facebook, YouTube, X",
            en: "PasteGo: download TikTok, Instagram, Facebook, YouTube, X",
        },
        description: Tr {
            vi: "Dán link hoặc cả tin nhắn có link để lưu video, ảnh và nhạc từ TikTok, Instagram, Facebook, YouTube Shorts, X về điện thoại. Không cần đăng nhập.",
            en: "Paste a link, or a whole message with one, to save videos, photos and music from TikTok, Instagram, Facebook, YouTube Shorts and X. No login.",
        },
        indexable: true,
        updated: "2026-12-09",
        footer: None,
    },
    Page {
        path: TIKTOK,
        name: Tr {
            vi: "Tải video TikTok",
            en: "TikTok downloader",
        },
        title: Tr {
            vi: "Tải video TikTok không logo, chất lượng cao | PasteGo",
            en: "Download TikTok videos without watermark | PasteGo",
        },
        description: Tr {
            vi: "Dán link TikTok để tải video không logo, chất lượng cao, hoặc ảnh và nhạc nền của bài ảnh về điện thoại. Miễn phí, không cần đăng nhập, không cần cài app.",
            en: "Paste a TikTok link to save the video without the watermark in high quality, or the photos and music of a photo post. Free, no login, no app.",
        },
        indexable: true,
        updated: "2026-11-25",
        footer: Some(FooterGroup::Platforms),
    },
    Page {
        path: INSTAGRAM,
        name: Tr {
            vi: "Tải video Instagram",
            en: "Instagram downloader",
        },
        title: Tr {
            vi: "Tải video, Reels và ảnh Instagram về điện thoại | PasteGo",
            en: "Download Instagram Reels, videos and photos | PasteGo",
        },
        description: Tr {
            vi: "Dán link Instagram để lưu Reels, video và ảnh, cả bài nhiều ảnh, về điện thoại với chất lượng cao. Chỉ bài công khai, không cần đăng nhập.",
            en: "Paste an Instagram link to save Reels, videos and photos, including multi-photo posts, to your phone in high quality. Public posts only, no login.",
        },
        indexable: true,
        updated: "2026-11-25",
        footer: Some(FooterGroup::Platforms),
    },
    Page {
        path: FACEBOOK,
        name: Tr {
            vi: "Tải video Facebook",
            en: "Facebook downloader",
        },
        title: Tr {
            vi: "Tải video Facebook về điện thoại, chất lượng cao | PasteGo",
            en: "Download Facebook videos in high quality | PasteGo",
        },
        description: Tr {
            vi: "Dán link Facebook để tải video và Reels về điện thoại với chất lượng cao nhất mà bài gốc có. Miễn phí, không cần đăng nhập, chỉ bài công khai.",
            en: "Paste a Facebook link to save videos and Reels to your phone in the best quality the post has. Free, no login, public posts only.",
        },
        indexable: true,
        updated: "2026-11-30",
        footer: Some(FooterGroup::Platforms),
    },
    Page {
        path: YOUTUBE,
        name: Tr {
            vi: "Tải video YouTube",
            en: "YouTube downloader",
        },
        title: Tr {
            vi: "Tải video YouTube Shorts 1080p về điện thoại | PasteGo",
            en: "Download YouTube Shorts in 1080p | PasteGo",
        },
        description: Tr {
            vi: "Dán link YouTube Shorts hoặc video ngắn tới 3 phút để lưu về điện thoại ở 1080p hoặc 720p, đủ hình và tiếng gốc. Không cần đăng nhập.",
            en: "Paste a YouTube Shorts link, or any video up to 3 minutes, to save it to your phone in 1080p or 720p with its original sound. No login.",
        },
        indexable: true,
        updated: "2026-12-09",
        footer: Some(FooterGroup::Platforms),
    },
    Page {
        path: X,
        name: Tr {
            vi: "Tải video X",
            en: "X downloader",
        },
        title: Tr {
            vi: "Tải video và ảnh X (Twitter) về điện thoại | PasteGo",
            en: "Download X (Twitter) videos and photos | PasteGo",
        },
        description: Tr {
            vi: "Dán link bài đăng X (Twitter) công khai để lưu video nhiều mức chất lượng hoặc ảnh kích thước gốc về điện thoại. Không cần đăng nhập.",
            en: "Paste a public X (Twitter) post link to save its video in several qualities, or its photos in full size, to your phone. No login needed.",
        },
        indexable: true,
        updated: "2026-12-09",
        footer: Some(FooterGroup::Platforms),
    },
    Page {
        path: INSTALL,
        name: Tr {
            vi: "Cài lên điện thoại",
            en: "Install on your phone",
        },
        title: Tr {
            vi: "Cài PasteGo lên điện thoại: Android và iPhone",
            en: "Install PasteGo on your phone: Android and iPhone",
        },
        description: Tr {
            vi: "Cách cài PasteGo lên màn hình chính trên Android và iPhone, chia sẻ link thẳng từ TikTok, Instagram, Facebook, và lưu video vào Thư viện ảnh.",
            en: "How to add PasteGo to the home screen on Android and iPhone, share links straight from TikTok, Instagram, Facebook, and save videos to Photos.",
        },
        indexable: true,
        updated: "2026-11-25",
        footer: Some(FooterGroup::Help),
    },
    Page {
        path: FAQ,
        name: Tr {
            vi: "Câu hỏi thường gặp",
            en: "FAQ",
        },
        title: Tr {
            vi: "Câu hỏi thường gặp: lưu video, lỗi, chất lượng | PasteGo",
            en: "FAQ: saving videos, errors, quality | PasteGo",
        },
        description: Tr {
            vi: "Video tải về nằm ở đâu, chuyển từ Tệp sang Ảnh trên iPhone, mở file ZIP, vì sao bài riêng tư không tải được, các nhãn chất lượng có nghĩa là gì.",
            en: "Where downloaded videos go, moving files from Files to Photos on iPhone, opening ZIP files, why private posts fail, and what the quality labels mean.",
        },
        indexable: true,
        updated: "2026-11-30",
        footer: Some(FooterGroup::Help),
    },
    Page {
        path: TERMS,
        name: Tr {
            vi: "Điều khoản sử dụng",
            en: "Terms of use",
        },
        title: Tr {
            vi: "Điều khoản sử dụng | PasteGo",
            en: "Terms of use | PasteGo",
        },
        description: Tr {
            vi: "Điều kiện dùng PasteGo: chỉ tải nội dung công khai, tôn trọng quyền của người đăng, giới hạn sử dụng, trách nhiệm của người dùng và luật áp dụng.",
            en: "The terms for using PasteGo: public content only, respect for the rights of people who post, usage limits, your responsibility and governing law.",
        },
        indexable: true,
        updated: "2026-11-25",
        footer: Some(FooterGroup::Legal),
    },
    Page {
        path: PRIVACY,
        name: Tr {
            vi: "Quyền riêng tư",
            en: "Privacy",
        },
        title: Tr {
            vi: "Chính sách quyền riêng tư | PasteGo",
            en: "Privacy policy | PasteGo",
        },
        description: Tr {
            vi: "PasteGo không cần tài khoản, không dùng cookie, không lưu file bạn tải. Dữ liệu nào được xử lý, giữ bao lâu, ai thấy được và quyền của bạn.",
            en: "What data PasteGo processes, how long it is kept, who can see it and what your rights are. No account needed, and downloaded files are not stored.",
        },
        indexable: true,
        updated: "2026-11-25",
        footer: Some(FooterGroup::Legal),
    },
    Page {
        path: COPYRIGHT,
        name: Tr {
            vi: "Bản quyền",
            en: "Copyright",
        },
        title: Tr {
            vi: "Bản quyền và yêu cầu gỡ nội dung | PasteGo",
            en: "Copyright and takedown requests | PasteGo",
        },
        description: Tr {
            vi: "Cách gửi yêu cầu chặn nội dung vi phạm bản quyền trên PasteGo: cần gửi gì, bao lâu có phản hồi, và PasteGo làm gì sau khi nhận yêu cầu hợp lệ.",
            en: "How to ask PasteGo to block content that infringes your copyright: what to send, how soon you get an answer, and what happens after a valid request.",
        },
        indexable: true,
        updated: "2026-11-25",
        footer: Some(FooterGroup::Legal),
    },
    Page {
        path: CONTACT,
        name: Tr {
            vi: "Liên hệ",
            en: "Contact",
        },
        title: Tr {
            vi: "Liên hệ | PasteGo",
            en: "Contact | PasteGo",
        },
        description: Tr {
            vi: "Liên hệ PasteGo qua email: yêu cầu gỡ nội dung, câu hỏi về quyền riêng tư, báo lỗi hoặc góp ý, và mỗi loại cần gửi kèm thông tin gì.",
            en: "Contact PasteGo by email: takedown requests, privacy questions, bug reports or feedback, and what to include with each kind of message.",
        },
        indexable: true,
        updated: "2026-11-25",
        footer: Some(FooterGroup::Legal),
    },
    Page {
        path: OFFLINE,
        name: Tr {
            vi: "Không có mạng",
            en: "Offline",
        },
        title: Tr {
            vi: "Không có mạng | PasteGo",
            en: "You are offline | PasteGo",
        },
        description: Tr {
            vi: "PasteGo cần kết nối mạng để lấy video. Bật Wi-Fi hoặc dữ liệu di động rồi thử lại.",
            en: "PasteGo needs an internet connection to get videos. Turn on Wi-Fi or mobile data and try again.",
        },
        indexable: false,
        updated: "2026-11-25",
        footer: None,
    },
];

/// The page at `path`.
///
/// # Panics
/// If `path` is not in [`PAGES`]: a typo in our own code, caught by the
/// first test that renders the page.
pub fn page(path: &str) -> &'static Page {
    PAGES
        .iter()
        .find(|p| p.path == path)
        .unwrap_or_else(|| panic!("page {path:?} is not in site::PAGES"))
}

/// Pages that belong in the sitemap.
pub fn indexable() -> impl Iterator<Item = &'static Page> {
    PAGES.iter().filter(|p| p.indexable)
}

/// One column of footer links.
#[derive(Debug)]
pub struct FooterColumn {
    pub title: &'static str,
    /// `(path, name)`
    pub links: Vec<(&'static str, &'static str)>,
}

/// The footer in `lang`, built once from [`PAGES`]: only pages that exist
/// get a link, and an empty group gets no column.
pub fn footer(lang: Lang) -> &'static [FooterColumn] {
    static FOOTERS: LazyLock<[Vec<FooterColumn>; 2]> =
        LazyLock::new(|| Lang::ALL.map(build_footer));
    let index = Lang::ALL.iter().position(|&l| l == lang).expect("in ALL");
    &FOOTERS[index]
}

fn build_footer(lang: Lang) -> Vec<FooterColumn> {
    FooterGroup::ALL
        .iter()
        .map(|&group| FooterColumn {
            title: group.title().get(lang),
            links: PAGES
                .iter()
                .filter(|p| p.footer == Some(group))
                .map(|p| (p.path, p.name.get(lang)))
                .collect(),
        })
        .filter(|column| !column.links.is_empty())
        .collect()
}

/// What pages need from the configuration, copied out once at startup.
#[derive(Debug, Clone)]
pub struct Site {
    /// `https://pastego.site` (no trailing `/`).
    pub base_url: String,
    pub contact_email: String,
    pub operator_name: String,
    /// The limits the Terms page quotes: the same numbers the server applies.
    pub limits: SiteLimits,
}

/// The configured limits, as the Terms page states them.
#[derive(Debug, Clone)]
pub struct SiteLimits {
    pub resolve_per_min: u32,
    pub streams_at_once: usize,
    pub max_filesize_mb: u64,
    pub max_duration_min: u64,
}

impl Site {
    pub fn from_config(config: &Config) -> Self {
        Self {
            base_url: config.public_base_url.clone(),
            contact_email: config.contact_email.clone(),
            operator_name: config.operator_name.clone(),
            limits: SiteLimits {
                resolve_per_min: config.rate_limit_resolve_per_min,
                streams_at_once: config.max_streams_per_ip,
                max_filesize_mb: config.max_filesize_mb,
                max_duration_min: config.max_duration_secs.div_ceil(60),
            },
        }
    }

    /// `"/ban-quyen"` → `"https://pastego.site/ban-quyen"`; the home page is
    /// `"https://pastego.site/"` (a URL with no path *is* `/`).
    pub fn absolute(&self, path: &str) -> String {
        format!("{}{path}", self.base_url)
    }
}

/// `"2026-11-25"` → `"25/11/2026"` (how dates are written in Vietnamese).
pub fn vi_date(iso: &str) -> String {
    let mut parts = iso.splitn(3, '-');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(y), Some(m), Some(d)) => format!("{d}/{m}/{y}"),
        _ => iso.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_unique_and_rooted() {
        for (i, a) in PAGES.iter().enumerate() {
            assert!(a.path.starts_with('/'), "{}", a.path);
            assert!(
                a.path == "/" || !a.path.ends_with('/'),
                "{}: no trailing slash",
                a.path
            );
            assert!(a.path.is_ascii(), "{}: slugs are plain ASCII", a.path);
            for b in &PAGES[i + 1..] {
                assert_ne!(a.path, b.path);
            }
        }
    }

    #[test]
    fn dates_look_like_dates() {
        for p in PAGES {
            let parts: Vec<&str> = p.updated.split('-').collect();
            assert_eq!(parts.len(), 3, "{}", p.path);
            assert!(parts.iter().all(|x| x.chars().all(|c| c.is_ascii_digit())));
        }
    }

    #[test]
    fn noindex_pages_are_never_in_the_footer() {
        for p in PAGES.iter().filter(|p| !p.indexable) {
            assert!(p.footer.is_none(), "{}", p.path);
        }
    }

    #[test]
    fn dates_in_vietnamese() {
        assert_eq!(vi_date("2026-11-25"), "25/11/2026");
    }

    #[test]
    fn absolute_urls() {
        let site = Site::from_config(&Config::default());
        assert_eq!(site.absolute("/"), "http://localhost:8080/");
        assert_eq!(
            site.absolute(INSTALL),
            "http://localhost:8080/huong-dan-cai-dat"
        );
    }
}
