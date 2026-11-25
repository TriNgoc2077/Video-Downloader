# M10 — Khung trang SSR & tài nguyên tĩnh

> Code của bài này: [`src/routes/pages.rs`](../../../src/routes/pages.rs), [`src/assets.rs`](../../../src/assets.rs), [`src/security.rs`](../../../src/security.rs), [`src/routes/mod.rs`](../../../src/routes/mod.rs) (`not_found`), [`src/lib.rs`](../../../src/lib.rs) (`build_app`), [`templates/`](../../../templates/), [`static/`](../../../static/), [`tests/pages_test.rs`](../../../tests/pages_test.rs)

Từ M10, server không chỉ trả JSON mà còn trả **trang HTML**. Bài này giải thích:

1. Phần Rust: askama (template biên dịch cùng code), `include_str!`/`include_bytes!`, `LazyLock`, hash bằng `sha2`, router con có lớp middleware riêng, fallback theo đường dẫn.
2. Kiến thức web quan trọng: CSP bằng hash (và vì sao cấm `style=""`), cache vĩnh viễn nhờ tên file có hash, vì sao không nén `/dl`.

---

## 1. askama: template được biên dịch

```rust
#[derive(Template)]
#[template(path = "home.html")]        // đọc templates/home.html lúc biên dịch
pub struct HomePage {
    pub layout: Layout,
}

let html: String = HomePage { layout: Layout::new() }.render()?;
```

- `#[derive(Template)]` là một **macro**. Lúc `cargo build`, nó đọc file `templates/home.html` rồi **sinh code Rust** để ghép chuỗi. Template không được đọc lúc chạy.
- Hệ quả: viết sai tên trường (`{{ layout.cs }}`) thì **build lỗi**, không đợi đến lúc có người mở trang. Đây là "type-safe template".
- `{% extends "base.html" %}` + `{% block content %}…{% endblock %}`: trang con chỉ điền vào các "ô trống" của layout chung. `base.html` đọc `layout.css`, `layout.app_js_url` từ struct của trang con, nên trang nào cũng phải có trường `layout`.
- `.render()` trả `Result<String, askama::Error>`. Lỗi gần như chỉ xảy ra khi template có bug, nên `pages::render` ghi log rồi trả JSON 500 quen thuộc.

### Tự động escape, và `|safe`

Với file `.html`, askama **tự escape** mọi `{{ … }}`: `<` thành `&lt;`, `"` thành `&#34;`… Nhờ vậy, sau này tiêu đề video chứa `<script>` cũng chỉ hiện ra như chữ.

`{{ layout.css|safe }}` **tắt** escape cho đúng chỗ này. Phải tắt vì CSS có dấu ngoặc kép (`content: ""`, `"Segoe UI"`). Nếu bị escape thành `&#34;`, CSS hỏng **và** mã hash trong CSP không còn khớp (xem "Kiến thức web"). Quy tắc: chỉ dùng `|safe` cho dữ liệu **của chính mình**, không bao giờ cho dữ liệu từ người dùng hay từ API.

## 2. Gói file vào binary: `include_str!` / `include_bytes!`

```rust
pub const CSS: &str = include_str!("../static/app.css");

const SOURCES: &[(&str, &[u8], &str)] = &[
    ("app.js", include_bytes!("../static/app.js"), "text/javascript; charset=utf-8"),
    ("icon.svg", include_bytes!("../static/icons/icon.svg"), "image/svg+xml"),
];
```

- Hai macro này **chép nội dung file vào chương trình lúc biên dịch**. Đường dẫn tính từ file `.rs` đang viết. Khi deploy chỉ cần một file binary, không cần mang theo thư mục `static/`.
- `include_str!` cho `&'static str` (bắt buộc UTF-8), `include_bytes!` cho `&'static [u8; N]` (byte bất kỳ). `'static` nghĩa là dữ liệu sống suốt chương trình, vì nó nằm ngay trong binary.
- Sửa `app.css` thì Cargo tự build lại, vì nó biết file đó được include.
- Kiểu `&[(&str, &[u8], &str)]` là **slice của tuple** (đã gặp ở M2). Thêm một file chỉ cần thêm một dòng.

## 3. `LazyLock`: tính một lần, dùng mãi

Hash của file không tính được lúc biên dịch (`sha2` không phải `const fn`), nhưng cũng không nên tính lại mỗi request. `LazyLock` (thư viện chuẩn) giải quyết đúng việc này:

```rust
pub static CSS_CSP_SOURCE: LazyLock<String> =
    LazyLock::new(|| format!("'sha256-{}'", STANDARD.encode(Sha256::digest(CSS))));
```

- Lần **đầu tiên** có code đọc `*CSS_CSP_SOURCE`, closure chạy và kết quả được lưu lại. Những lần sau chỉ đọc giá trị đã lưu.
- An toàn khi nhiều request cùng đọc lần đầu: chỉ một luồng chạy closure, các luồng khác chờ. Không cần `Mutex`.
- `*CSS_CSP_SOURCE` (dấu `*`) "mở hộp" `LazyLock<String>` ra `String`, giống `Deref` của `Arc` ở Phase 1.
- `CSP` trong `security.rs` dùng `CSS_CSP_SOURCE`, và `ASSETS` trong `assets.rs` cũng là `LazyLock`. Chuỗi phụ thuộc này tự chạy đúng thứ tự.

### Hash ra chữ hex

```rust
let hex: String = Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect();
let hash = &hex[..HASH_HEX_LEN];       // 10 ký tự đầu
```

`{b:02x}` in một byte ra 2 chữ số hex (thêm số 0 ở đầu nếu cần). `.collect()` vào `String` nối tất cả lại. Không cần thêm crate `hex` chỉ cho một dòng.

## 4. Router con, mỗi nhóm một lớp middleware

```rust
let pages = Router::new()
    .route("/", get(routes::pages::home))
    .route("/static/{file}", get(routes::pages::asset))
    .layer(CompressionLayer::new());          // chỉ bọc 2 route trên
...
Router::new()
    .merge(pages)
    .merge(resolve)
    .merge(downloads)
```

- `.layer(…)` trên router con chỉ bọc **các route của router đó**. Sau `merge`, `/dl` và `/zip` vẫn **không** đi qua lớp nén.
- Vì sao không nén tải file: nén làm thay đổi số byte, nên `Content-Length` và `Range` (tải tiếp từ byte thứ N, M6) mất ý nghĩa. Video cũng không nhỏ đi được bao nhiêu vì đã nén sẵn. Có test `downloads_are_never_compressed` để giữ quy tắc này.
- Trang chủ từ khoảng 11 KB còn khoảng 4,3 KB khi nén brotli. `CompressionLayer` tự chọn gzip hoặc br theo header `Accept-Encoding` của trình duyệt.

## 5. Fallback theo đường dẫn

```rust
pub async fn not_found(uri: Uri) -> Response {
    if is_machine_path(uri.path()) { AppError::new(ErrorCode::NotFound).into_response() }
    else { pages::not_found_page() }
}

fn is_machine_path(path: &str) -> bool {
    ["/api", "/dl", "/zip"].iter().any(|prefix| {
        path.strip_prefix(prefix)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    })
}
```

- `Uri` là một **extractor** (như `Path`, `State`). axum tự điền nó từ request.
- `strip_prefix` trả `Option<&str>`. `is_some_and(|rest| …)` nghĩa là "có giá trị **và** giá trị đó thoả điều kiện". Nhờ vậy `/apiary` không bị tính là `/api`.
- Hai nhánh của `if … else` phải cùng kiểu. `pages::not_found_page()` đã trả `Response`, còn `AppError` thì chưa, nên nhánh đó được đổi về `Response` bằng `.into_response()`.
- **Test cũ thay đổi có chủ đích**: `health_test` trước đây kiểm `/does-not-exist` trả JSON. Từ M10, đường dẫn đó trả trang 404 HTML, nên test được đổi thành `/api/does-not-exist` (vẫn JSON). Trang 404 HTML được kiểm trong `pages_test`.

## 6. `impl Template` làm tham số

```rust
pub fn render(status: StatusCode, page: &impl Template) -> Response
```

`&impl Template` nghĩa là "một tham chiếu tới **bất kỳ kiểu nào** cài trait `Template`". Viết như vậy gọn hơn generic `fn render<T: Template>(…, page: &T)`; hai cách tương đương. `HomePage` và `ErrorPage` dùng chung một hàm, nên header bảo mật chỉ phải viết một lần.

---

## Kiến thức web

### CSP bằng hash

`Content-Security-Policy` là danh sách nguồn mà trang được phép dùng. Trình duyệt **tự chặn** mọi thứ ngoài danh sách:

| Chỉ thị | Ý nghĩa ở PasteGo |
|---|---|
| `script-src 'self'` | Chỉ chạy JS từ chính server (`/static/app.….js`). Script viết thẳng trong HTML (inline) bị chặn, nên nếu kẻ xấu chèn được `<script>` vào trang thì nó cũng không chạy |
| `style-src 'sha256-…'` | Chỉ cho đúng **một** khối `<style>` có nội dung khớp hash này |
| `img-src … https://*.fbcdn.net …` | Thumbnail lấy thẳng từ CDN. Danh sách dựng từ `CDN_DOMAINS` (M6), một nguồn duy nhất |
| `frame-ancestors 'none'` | Trang khác không được nhúng PasteGo vào iframe (chống clickjacking) |

**Vì sao cấm `style="…"`**: hash chỉ cho phép khối `<style>`. Thuộc tính `style=""` trên thẻ là một inline style khác, không khớp hash nên **bị chặn âm thầm**: trang trông sai mà không báo lỗi rõ. Cách thay thế: dùng class, hoặc đổi qua JS bằng `el.style.height = …` (CSSOM). CSP cho phép cách này vì đó là code JS đã được phép chạy. `app.js` dùng đúng cách này để ô nhập tự giãn.

Test `csp_hash_matches_the_inlined_style` lấy **đúng phần chữ nằm giữa `<style>` và `</style>` trong HTML thật**, tính hash rồi so với header. Nếu chỉ hash file `app.css` thì test không bắt được lỗi do template làm thay đổi CSS (escape, khoảng trắng).

### Tên file có hash + `immutable`

- `app.js` được phục vụ ở `/static/app.580da68d08.js`, kèm `Cache-Control: public, max-age=31536000, immutable`. Trình duyệt giữ file này một năm **mà không hỏi lại server**.
- Sửa `app.js` thì hash đổi, tên đổi, nên trang dẫn tới file mới. File cũ không bao giờ bị phục vụ nhầm. Tên cũ bây giờ trả 404.
- Đổi lại, **trang HTML** phải có `Cache-Control: no-cache` (luôn hỏi lại server). Nếu HTML bị cache, người dùng cũ sẽ không bao giờ thấy tên file mới.
- CSS **không** có file riêng mà nằm luôn trong HTML. Trang hiện ra ngay mà không chờ thêm request nào (không có "render-blocking").

### `Referrer-Policy: no-referrer`

Khi trang tải ảnh từ CDN, trình duyệt mặc định gửi kèm `Referer: http://pastego…/`. Một số CDN từ chối Referer lạ, và cũng không cần cho họ biết trang nào đang hỏi. `no-referrer` tắt hẳn header này.

---

## Ghi chú thiết kế (để nhớ khi làm M11–M15)

- Màu nằm trong **biến CSS** ở `:root`. Chế độ tối chỉ cần định nghĩa lại các biến trong `@media (prefers-color-scheme: dark)`, các phần còn lại giữ nguyên.
- **Hiệu ứng rẻ**: chỉ dùng animation cho `transform`/`opacity`. GPU xử lý hai thuộc tính này mà không phải vẽ lại trang. Hai vệt sáng ở nền là gradient **tĩnh**, chỉ vẽ một lần. Không dùng `filter: blur()` hay `backdrop-filter`, vì chúng tốn tài nguyên trên điện thoại khi cuộn.
- Người dùng bật "giảm chuyển động" (`prefers-reduced-motion: reduce`) thì mọi hiệu ứng đều tắt.

## Thử tay

1. **CSP chặn thật**: thêm `style="color:red"` vào thẻ `<h1>` trong `templates/home.html`, `cargo run`, mở `http://127.0.0.1:8080/`. Chữ có đỏ không? Mở DevTools (F12) → Console, đọc lỗi. Sau đó chạy `cargo test --test pages_test`: test nào bắt được?
2. **Escape**: trong `base.html`, đổi `{{ layout.css|safe }}` thành `{{ layout.css }}`, build rồi mở trang. Chuyện gì xảy ra với giao diện? Test nào đỏ?
3. **Hash đổi tên**: thêm một dòng comment vào `static/app.js`, `cargo run`, `curl -s localhost:8080/ | grep app.` để xem tên file. So với tên trước khi sửa. Thử `curl -I` vào tên cũ.
4. **Nén**: `curl -s -o /dev/null -w '%{size_download}\n' localhost:8080/`, rồi làm lại với `-H 'Accept-Encoding: br'`. Chênh bao nhiêu?
5. **Compiler bắt lỗi template**: đổi `{{ layout.icon_url }}` thành `{{ layout.icon }}` rồi `cargo build`. Đọc lỗi: askama chỉ ra ở đâu?

## Tự kiểm tra

- Vì sao CSS được nhúng vào HTML, còn JS lại là file riêng có hash?
- `|safe` được dùng ở đâu, và vì sao không bao giờ được dùng cho tiêu đề video?
- Nếu đặt `CompressionLayer` lên router **ngoài cùng** thay vì router `pages`, test nào sẽ đỏ, và người dùng sẽ gặp lỗi gì?
- `LazyLock` khác `const` ở chỗ nào? Vì sao hash không đặt được trong `const`?
