//! Every public page of the site, in one list.
//!
//! The routes, the footer, `sitemap.xml`, the page cache and the tests all
//! read [`PAGES`]. A page added here is routed, rendered, listed in the
//! sitemap and linked from the footer; a page that is routed but missing here
//! fails the tests (`tests/seo_test.rs`).

use std::sync::LazyLock;

use crate::config::Config;

/// One page of the site.
#[derive(Debug)]
pub struct Page {
    /// `"/"`, `"/huong-dan-cai-dat"`, …
    pub path: &'static str,
    /// Short name: footer link, breadcrumb, `og:title` of sub-pages.
    pub name: &'static str,
    /// `<title>`: at most 60 characters, unique.
    pub title: &'static str,
    /// `<meta name="description">`: 70–160 characters, unique.
    pub description: &'static str,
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

    fn title(self) -> &'static str {
        match self {
            Self::Platforms => "Tải video",
            Self::Help => "Trợ giúp",
            Self::Legal => "Thông tin",
        }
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
        name: "Trang chủ",
        title: "PasteGo: tải video TikTok, Instagram, Facebook, YouTube, X",
        description: "Dán link hoặc cả tin nhắn có link để lưu video, ảnh và nhạc từ TikTok, Instagram, Facebook, YouTube Shorts, X về điện thoại. Không cần đăng nhập.",
        indexable: true,
        updated: "2026-12-09",
        footer: None,
    },
    Page {
        path: TIKTOK,
        name: "Tải video TikTok",
        title: "Tải video TikTok không logo, chất lượng cao | PasteGo",
        description: "Dán link TikTok để tải video không logo, chất lượng cao, hoặc ảnh và nhạc nền của bài ảnh về điện thoại. Miễn phí, không cần đăng nhập, không cần cài app.",
        indexable: true,
        updated: "2026-11-25",
        footer: Some(FooterGroup::Platforms),
    },
    Page {
        path: INSTAGRAM,
        name: "Tải video Instagram",
        title: "Tải video, Reels và ảnh Instagram về điện thoại | PasteGo",
        description: "Dán link Instagram để lưu Reels, video và ảnh, cả bài nhiều ảnh, về điện thoại với chất lượng cao. Chỉ bài công khai, không cần đăng nhập.",
        indexable: true,
        updated: "2026-11-25",
        footer: Some(FooterGroup::Platforms),
    },
    Page {
        path: FACEBOOK,
        name: "Tải video Facebook",
        title: "Tải video Facebook về điện thoại, chất lượng cao | PasteGo",
        description: "Dán link Facebook để tải video và Reels về điện thoại với chất lượng cao nhất mà bài gốc có. Miễn phí, không cần đăng nhập, chỉ bài công khai.",
        indexable: true,
        updated: "2026-11-30",
        footer: Some(FooterGroup::Platforms),
    },
    Page {
        path: YOUTUBE,
        name: "Tải video YouTube",
        title: "Tải video YouTube Shorts 1080p về điện thoại | PasteGo",
        description: "Dán link YouTube Shorts hoặc video ngắn tới 3 phút để lưu về điện thoại ở 1080p hoặc 720p, đủ hình và tiếng gốc. Không cần đăng nhập.",
        indexable: true,
        updated: "2026-12-09",
        footer: Some(FooterGroup::Platforms),
    },
    Page {
        path: X,
        name: "Tải video X",
        title: "Tải video và ảnh X (Twitter) về điện thoại | PasteGo",
        description: "Dán link bài đăng X (Twitter) công khai để lưu video nhiều mức chất lượng hoặc ảnh kích thước gốc về điện thoại. Không cần đăng nhập.",
        indexable: true,
        updated: "2026-12-09",
        footer: Some(FooterGroup::Platforms),
    },
    Page {
        path: INSTALL,
        name: "Cài lên điện thoại",
        title: "Cài PasteGo lên điện thoại: Android và iPhone",
        description: "Cách cài PasteGo lên màn hình chính trên Android và iPhone, chia sẻ link thẳng từ TikTok, Instagram, Facebook, và lưu video vào Thư viện ảnh.",
        indexable: true,
        updated: "2026-11-25",
        footer: Some(FooterGroup::Help),
    },
    Page {
        path: FAQ,
        name: "Câu hỏi thường gặp",
        title: "Câu hỏi thường gặp: lưu video, lỗi, chất lượng | PasteGo",
        description: "Video tải về nằm ở đâu, chuyển từ Tệp sang Ảnh trên iPhone, mở file ZIP, vì sao bài riêng tư không tải được, các nhãn chất lượng có nghĩa là gì.",
        indexable: true,
        updated: "2026-11-30",
        footer: Some(FooterGroup::Help),
    },
    Page {
        path: TERMS,
        name: "Điều khoản sử dụng",
        title: "Điều khoản sử dụng | PasteGo",
        description: "Điều kiện dùng PasteGo: chỉ tải nội dung công khai, tôn trọng quyền của người đăng, giới hạn sử dụng, trách nhiệm của người dùng và luật áp dụng.",
        indexable: true,
        updated: "2026-11-25",
        footer: Some(FooterGroup::Legal),
    },
    Page {
        path: PRIVACY,
        name: "Quyền riêng tư",
        title: "Chính sách quyền riêng tư | PasteGo",
        description: "PasteGo không cần tài khoản, không dùng cookie, không lưu file bạn tải. Dữ liệu nào được xử lý, giữ bao lâu, ai thấy được và quyền của bạn.",
        indexable: true,
        updated: "2026-11-25",
        footer: Some(FooterGroup::Legal),
    },
    Page {
        path: COPYRIGHT,
        name: "Bản quyền",
        title: "Bản quyền và yêu cầu gỡ nội dung | PasteGo",
        description: "Cách gửi yêu cầu chặn nội dung vi phạm bản quyền trên PasteGo: cần gửi gì, bao lâu có phản hồi, và PasteGo làm gì sau khi nhận yêu cầu hợp lệ.",
        indexable: true,
        updated: "2026-11-25",
        footer: Some(FooterGroup::Legal),
    },
    Page {
        path: CONTACT,
        name: "Liên hệ",
        title: "Liên hệ | PasteGo",
        description: "Liên hệ PasteGo qua email: yêu cầu gỡ nội dung, câu hỏi về quyền riêng tư, báo lỗi hoặc góp ý, và mỗi loại cần gửi kèm thông tin gì.",
        indexable: true,
        updated: "2026-11-25",
        footer: Some(FooterGroup::Legal),
    },
    Page {
        path: OFFLINE,
        name: "Không có mạng",
        title: "Không có mạng | PasteGo",
        description: "PasteGo cần kết nối mạng để lấy video. Bật Wi-Fi hoặc dữ liệu di động rồi thử lại.",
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

/// The footer, built once from [`PAGES`]: only pages that exist get a link,
/// and an empty group gets no column.
pub static FOOTER: LazyLock<Vec<FooterColumn>> = LazyLock::new(|| {
    FooterGroup::ALL
        .iter()
        .map(|&group| FooterColumn {
            title: group.title(),
            links: PAGES
                .iter()
                .filter(|p| p.footer == Some(group))
                .map(|p| (p.path, p.name))
                .collect(),
        })
        .filter(|column| !column.links.is_empty())
        .collect()
});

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
