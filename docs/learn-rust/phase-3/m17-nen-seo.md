# M17 — Nền SEO chung: danh sách trang, canonical, OG, robots, sitemap, trang dựng sẵn

> Code của bài này: [`src/site.rs`](../../../src/site.rs), [`src/page_cache.rs`](../../../src/page_cache.rs), [`src/routes/seo.rs`](../../../src/routes/seo.rs), [`src/routes/pages.rs`](../../../src/routes/pages.rs) (`Layout`, `render_site_page`, `site_page`), [`src/config.rs`](../../../src/config.rs) (`parse_base_url`), [`templates/base.html`](../../../templates/base.html), [`tests/seo_test.rs`](../../../tests/seo_test.rs)

M17 không thêm tính năng người dùng thấy ngay. Nó dựng **khung** để mọi trang của Phase 3 (pháp lý, landing, FAQ) tự có đủ thẻ cho Google và cho xem trước khi chia sẻ link. Bài này giải thích:

1. Một danh sách trang duy nhất (`const` mảng struct) và cách để **router đọc từ danh sách** (`fold`).
2. Dựng trang một lần lúc khởi động + `ETag` / `304`.
3. Kiểm `PUBLIC_BASE_URL` bằng crate `url`.
4. Kiến thức web: canonical, `robots.txt` ≠ `noindex`, sitemap, Open Graph, JSON-LD.

---

## 1. Một danh sách trang: `const PAGES: &[Page]`

```rust
pub struct Page {
    pub path: &'static str,
    pub title: &'static str,
    pub indexable: bool,
    pub footer: Option<FooterGroup>,
    // …
}

pub const PAGES: &[Page] = &[
    Page { path: HOME, name: "Trang chủ", title: "PasteGo: tải video…", indexable: true, … },
    Page { path: INSTALL, … },
    Page { path: OFFLINE, indexable: false, … },
];
```

- `&'static str`: chuỗi viết thẳng trong code nằm trong file chạy, sống suốt chương trình, nên struct giữ **tham chiếu** tới nó mà không cần `String` (không cấp phát gì).
- Vì mọi trường đều là giá trị biết lúc biên dịch, cả mảng là một `const`: không có code khởi tạo nào chạy.
- `&[Page]` là **slice**: không ghi độ dài vào kiểu, thêm trang không phải sửa chỗ nào khác.

Trước M17, tiêu đề của trang nằm trong template (`{% block title %}`). Giờ nó nằm trong danh sách, và **bốn chỗ cùng đọc**: template (`layout.title`), footer, `sitemap.xml`, và test. Không còn chỗ nào để hai bản lệch nhau.

### Router đọc từ danh sách: `fold`

```rust
let pages = site::PAGES
    .iter()
    .fold(Router::new(), |router, page| {
        router.route(page.path, get(routes::pages::site_page))
    })
    .route("/share", get(routes::pages::share))
    // …
```

`fold(khởi_đầu, |giá_trị_hiện_tại, phần_tử| giá_trị_mới)` đi qua từng phần tử và **tích luỹ** một giá trị, giống `reduce` của JS có giá trị đầu. Ở đây giá trị tích luỹ là cái `Router`: mỗi trang thêm một route. `Router::route` nhận `self` (lấy quyền sở hữu) và trả lại router mới, nên nó khớp đúng với `fold`.

Kết quả: **một trang không thể có route mà không có trong danh sách**. Còn chiều ngược lại (ai đó viết tay `.route("/trang-moi", …)`), test `every_hand_written_route_is_known` đọc chính file `src/lib.rs` bằng `include_str!` và báo đỏ nếu thấy đường dẫn lạ.

### `LazyLock` cho footer

```rust
pub static FOOTER: LazyLock<Vec<FooterColumn>> = LazyLock::new(|| { … PAGES.iter().filter(…) … });
```

Footer cần `Vec` (cấp phát lúc chạy), nên không thể là `const`. `LazyLock` (đã gặp ở M10) tính một lần, lần đầu có người đọc. `Layout` giữ `&'static [FooterColumn]` (`FOOTER.as_slice()`): mượn, không sao chép.

## 2. Dựng sẵn lúc khởi động + `ETag`

HTML của trang chủ không phụ thuộc vào người hỏi: nó chỉ đổi khi build mới hoặc đổi cấu hình. Nên `PageCache::build` dựng **mọi trang trong danh sách một lần** khi tạo `AppState`:

```rust
let pages = site::PAGES.iter().map(|page| {
    let html = render_site_page(site, page).unwrap_or_else(|e| panic!("rendering {}: {e}", page.path));
    (page.path, Cached { html: Bytes::from(html), etag: etag_of(html.as_bytes()) })
}).collect();   // → HashMap<&'static str, Cached>
```

- `collect()` biết phải tạo `HashMap` vì trường `pages` có kiểu đó: Rust **suy kiểu từ chỗ nhận**.
- `panic!` lúc khởi động là cố ý: template hỏng là lỗi của mình. Server **không chịu chạy** còn hơn là chạy rồi trả 500 cho mọi người. Test nào cũng tạo `AppState`, nên lỗi này hiện ra ở `cargo test` trước.
- `Bytes` là bộ đếm tham chiếu (giống `Arc<[u8]>`): `page.html.clone()` cho mỗi request **không sao chép** trang, chỉ tăng bộ đếm.

### `If-None-Match` → `304`

```rust
fn matches_etag(request: &HeaderMap, etag: &HeaderValue) -> bool {
    let ours = strip_weak(etag.to_str().unwrap_or_default());
    request.get_all(header::IF_NONE_MATCH).iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .map(str::trim)
        .any(|tag| tag == "*" || strip_weak(tag) == ours)
}
```

- `get_all` lấy **mọi** dòng header cùng tên (HTTP cho phép lặp), `flat_map` tách từng dòng theo dấu phẩy thành một dãy phẳng. Chuỗi iterator này đọc như một câu: "lấy mọi giá trị → bỏ cái không đọc được → tách theo phẩy → cắt khoảng trắng → có cái nào khớp không".
- `any` dừng ngay ở phần tử khớp đầu tiên (giống `Array.prototype.some`).

## 3. Kiểm `PUBLIC_BASE_URL`

```rust
let url = url::Url::parse(raw.trim()).map_err(|e| error(&e.to_string()))?;
if url.host_str().is_none_or(str::is_empty) { return Err(error("has no host")); }
if url.path() != "/" || url.query().is_some() || url.fragment().is_some() { … }
Ok(url.as_str().trim_end_matches('/').to_string())
```

- `Url::parse("pastego.site")` **lỗi** (không có scheme), đúng điều mình muốn: thiếu `https://` thì mọi canonical thành link tương đối, sai hết.
- `is_none_or(f)`: `true` nếu `None`, hoặc nếu `Some(x)` và `f(x)`. Cặp với `is_some_and` đã gặp ở M10.
- `Url` tự chuẩn hoá: chữ hoa → chữ thường, bỏ cổng mặc định (`:443`). Test `base_url_is_checked_and_normalised` liệt kê các dạng được nhận và bị từ chối.
- `cfg!(debug_assertions)` trong `main.rs` là `true` ở bản debug, `false` ở `--release`. Bản release mà vẫn trỏ `localhost` thì log `warn`: dấu hiệu quên cấu hình khi deploy.

---

## Kiến thức web

### Canonical
`<link rel="canonical" href="https://pastego.site/huong-dan-cai-dat">` nói với Google: "địa chỉ chính thức của trang này là đây". Cùng một trang có thể mở bằng nhiều URL (`?source=pwa`, `www.`, `http://`), canonical gom chúng về một. Nó phải là **URL tuyệt đối**, nên cần `PUBLIC_BASE_URL`.

Trang `noindex` (`/share`, `/offline`, trang lỗi) **không** có canonical: "đừng index trang này" đi kèm "bản chính thức ở đây" là hai tín hiệu ngược nhau.

### `robots.txt` chặn *thu thập*, không chặn *index*
`Disallow: /api/` nghĩa là "đừng tải các URL này". Nhưng nếu nơi khác có link tới một URL bị chặn, Google **vẫn có thể** đưa URL đó vào kết quả (không có nội dung). Muốn một trang chắc chắn không lên kết quả thì trang đó phải **cho tải** và nói `noindex`. Vì vậy `/offline` không bị chặn trong `robots.txt` mà tự nói `noindex`. `/share` bị chặn vì crawler mở nó sẽ chạy phân tích link thật.

### Sitemap
Danh sách URL muốn Google biết, kèm `<lastmod>` (ngày nội dung đổi). Google không bắt buộc theo, nhưng nó giúp trang mới được tìm thấy sớm. Ngày lấy từ trường `updated` của danh sách trang: sửa nội dung trang nào thì sửa ngày của trang đó.

### Open Graph / Twitter card
Khi dán link vào Zalo, Messenger, Facebook…, app đọc `og:title`, `og:description`, `og:image` để vẽ ô xem trước. Ảnh nên là 1200×630, URL tuyệt đối. `static/og/og.svg` vẽ ảnh này bằng Chrome headless (cùng cách với icon ở M14) để chữ tiếng Việt có dấu hiện đúng font.

### JSON-LD (schema.org)
Khối `<script type="application/ld+json">` mô tả trang bằng dữ liệu có cấu trúc: trang chủ là một `WebApplication` miễn phí, trang con có `BreadcrumbList`. Trình duyệt **không chạy** khối này (kiểu không phải JavaScript), nên CSP không chặn nó.

Hai nguyên tắc:
- **Chỉ ghi điều có thật**: không bịa điểm đánh giá hay số người dùng. Google coi đó là spam. Rich Results Test sẽ báo `WebApplication` "thiếu `aggregateRating`": chấp nhận.
- Dữ liệu có cấu trúc phải **khớp với thứ người xem thấy**: vì vậy breadcrumb "Trang chủ › Cài lên điện thoại" cũng hiện trên trang.

### `ETag` yếu (`W/"…"`)
`ETag` là "số phiên bản" của một phản hồi. Trình duyệt gửi lại nó trong `If-None-Match`; còn khớp thì server trả `304` không có thân. Tag **mạnh** hứa "từng byte giống hệt"; nhưng lớp nén có thể gửi cùng trang dạng gzip hoặc không, khác byte, nên dùng tag **yếu**: "cùng nội dung".

Kết quả đo (Lighthouse, trung vị 3 lần):

| Trang | Performance | Accessibility | Best Practices | SEO | Truyền tải |
|---|---|---|---|---|---|
| `/` | 100 | 100 | 100 | 100 | 29,6 KB |
| `/huong-dan-cai-dat` | 100 | 100 | 100 | 100 | 29,1 KB |

---

## Thử tay

1. Thêm một trang giả vào `PAGES` (ví dụ `/thu`) mà không thêm nhánh vào `render_site_page`. Chạy `cargo test`: server từ chối khởi động ở test đầu tiên, báo `no template for site page "/thu"`.
2. Sửa tiêu đề trang chủ cho dài hơn 60 ký tự. Test `every_site_page_has_its_title_description_and_one_h1` báo số **ký tự** (không phải byte): thử in `"Cài".len()` và `"Cài".chars().count()` để thấy khác nhau.
3. Chạy server rồi `curl -sI http://localhost:8080/` để lấy `etag`, sau đó `curl -sI -H 'If-None-Match: W/"…"' http://localhost:8080/`: thấy `304`.
4. Đặt `PUBLIC_BASE_URL=pastego.site` trong `.env` rồi `cargo run`: server dừng ngay, báo lỗi rõ.
