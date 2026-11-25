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
    Help,
    Legal,
}

impl FooterGroup {
    const ALL: [Self; 2] = [Self::Help, Self::Legal];

    fn title(self) -> &'static str {
        match self {
            Self::Help => "Trợ giúp",
            Self::Legal => "Thông tin",
        }
    }
}

pub const HOME: &str = "/";
pub const INSTALL: &str = "/huong-dan-cai-dat";
pub const OFFLINE: &str = "/offline";

pub const PAGES: &[Page] = &[
    Page {
        path: HOME,
        name: "Trang chủ",
        title: "PasteGo: tải video TikTok, Instagram, Facebook về điện thoại",
        description: "Dán link hoặc cả tin nhắn có link để lưu video, ảnh và nhạc từ TikTok, Instagram, Facebook về điện thoại. Không cần đăng nhập, không cần cài app.",
        indexable: true,
        updated: "2026-11-25",
        footer: None,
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
}

impl Site {
    pub fn from_config(config: &Config) -> Self {
        Self {
            base_url: config.public_base_url.clone(),
            contact_email: config.contact_email.clone(),
            operator_name: config.operator_name.clone(),
        }
    }

    /// `"/ban-quyen"` → `"https://pastego.site/ban-quyen"`; the home page is
    /// `"https://pastego.site/"` (a URL with no path *is* `/`).
    pub fn absolute(&self, path: &str) -> String {
        format!("{}{path}", self.base_url)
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
    fn absolute_urls() {
        let site = Site::from_config(&Config::default());
        assert_eq!(site.absolute("/"), "http://localhost:8080/");
        assert_eq!(
            site.absolute(INSTALL),
            "http://localhost:8080/huong-dan-cai-dat"
        );
    }
}
