# M34 — Khung song ngữ (tiếng Anh + tiếng Việt)

File liên quan: [`src/i18n.rs`](../../../src/i18n.rs) (chọn ngôn ngữ, `/lang`, dịch lỗi JSON), [`src/text.rs`](../../../src/text.rs) (bảng chữ ngắn), [`src/site.rs`](../../../src/site.rs) (`Tr` cho tên / tiêu đề / mô tả, `footer(lang)`), [`src/page_cache.rs`](../../../src/page_cache.rs), [`src/routes/pages.rs`](../../../src/routes/pages.rs), [`tests/i18n_test.rs`](../../../tests/i18n_test.rs), [`tests/ui/specs/lang.spec.js`](../../../tests/ui/specs/lang.spec.js). Kế hoạch: [phase-5-plan.md §5.5](../../phases/phase-5-plan.md), D35.

## 1. Một request có đúng một ngôn ngữ: `enum Lang`

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lang { Vi, En }
```

- `Copy`: `Lang` nhỏ (một byte), nên truyền đi đâu cũng được **chép**, không phải "mượn" (`&`) hay "chuyển quyền sở hữu". Đây là lý do code viết `lang` thoải mái mà không cần `&lang` hay `.clone()`.
- `PartialEq, Eq, Hash`: để dùng `Lang` trong khoá của `HashMap` (bộ nhớ đệm trang, mục 4).
- `Lang::from_headers` đọc lần lượt cookie `pg_lang`, rồi thẻ đầu tiên của `Accept-Language`, rồi mặc định tiếng Việt.

## 2. Cho handler nhận `lang: Lang` như một tham số: trait `FromRequestParts`

```rust
impl<S: Send + Sync> FromRequestParts<S> for Lang {
    type Rejection = std::convert::Infallible;
    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        Ok(Self::from_headers(&parts.headers))
    }
}
```

axum gọi các tham số của handler là **extractor** (`State`, `Path`, `RawQuery`…). Viết `impl FromRequestParts for Lang` nghĩa là "dạy" axum cách lấy `Lang` từ request. Sau đó handler chỉ cần khai báo:

```rust
pub async fn share(lang: Lang, RawQuery(query): RawQuery) -> Response
```

`Infallible` là kiểu **không có giá trị nào**: `Result<Lang, Infallible>` không bao giờ là `Err`. Đây là cách nói với compiler rằng bước này không thể thất bại.

## 3. Thiếu bản dịch thì không biên dịch được

```rust
pub struct Text { pub paste: &'static str, pub go: &'static str, … }
pub static VI: Text = Text { paste: "Dán", go: "Lấy video", … };
pub static EN: Text = Text { paste: "Paste", go: "Get video", … };
```

Rust bắt **mọi trường** của struct phải có giá trị khi tạo. Thêm trường `install_link_short` vào `Text` mà quên điền cho `EN` → `error[E0063]: missing field`. Đây là lý do dùng struct thay vì file JSON `locales/en.json`: với JSON, thiếu khoá chỉ lộ ra lúc chạy, bằng một chữ trống trên trang.

Chữ cho JavaScript (`ClientText`) cũng vậy, thêm `#[derive(Serialize)]` + `#[serde(rename_all = "camelCase")]`: trường `busy_youtube` thành khoá `"busyYoutube"` trong JSON mà `app.js` đọc. Test `script_texts_in_vietnamese_are_unchanged` so JSON tiếng Việt với bản cũ (`tests/fixtures/pg_text.vi.json`): chuyển 54 câu sang Rust mà sai một chữ là test báo.

`Tr { vi, en }` là "một câu, hai bản" cho những chỗ chỉ có vài câu (tên trang, câu lỗi): `page.title.get(lang)`.

## 4. Bộ nhớ đệm hai bản và chuyện `&'static str` trong khoá tuple

Mỗi trang giờ render **hai bản** lúc khởi động: `HashMap<(&'static str, Lang), Cached>`.

Khi tra, đường dẫn của request là `&str` sống ngắn (mượn từ `Uri`). Với khoá là `&'static str` đơn thuần, `HashMap::get` chấp nhận `&str` ngắn hơn nhờ trait `Borrow`. Nhưng với khoá là **tuple** `(&'static str, Lang)` thì không có `Borrow` tương ứng, và compiler báo `lifetime may not live long enough`. Cách giải: tìm bản `&'static str` của chính mình trong `site::PAGES` trước (`static_path`), rồi mới tra.

## 5. Middleware đổi câu lỗi JSON sang tiếng Anh

Handler và các lớp giới hạn (429) vẫn tạo lỗi bằng tiếng Việt. Lớp `i18n::localize_errors` đứng ngoài, nhìn vào `response.extensions()`: nếu có `ErrorCode` (đã gắn từ `AppError::into_response`) và request là tiếng Anh, nó:

```rust
let (mut parts, _) = response.into_parts();      // tách "phần đầu" (status, headers) và body
parts.headers.remove(header::CONTENT_LENGTH);    // body mới dài khác
Response::from_parts(parts, error::json_body(code, lang).into())
```

Giữ `parts` nghĩa là giữ nguyên status và các header như `Retry-After`. Test `an_english_429_keeps_retry_after` giữ điều này.

## 6. Nút `EN | VI` và chuyện chuyển hướng ra ngoài (open redirect)

`/lang/en?next=/tai-video-x` đặt cookie rồi trả `303 See Other` về `next`. Nếu nhận `next` tuỳ ý, kẻ xấu gửi link `pastego.site/lang/en?next=//evil.com` thì trang của mình đưa người dùng sang trang khác. Chặn bằng bộ lọc ("bắt đầu bằng `/`, không có `//`") vẫn hở: `/%09/evil.com` giải mã thành `/<tab>/evil.com`, và trình duyệt bỏ ký tự tab, đọc thành `//evil.com`. Vì vậy dùng **danh sách trắng**: `next` phải trùng đúng một đường dẫn trong `site::PAGES`, nếu không thì về `/`.

## 7. Một địa chỉ, hai nội dung: `Vary`, `ETag`, `Content-Language`

- **`Vary: Cookie, Accept-Language`** báo cho trình duyệt và proxy rằng cùng địa chỉ có thể trả nội dung khác tuỳ hai header này, nên phải lưu riêng từng bản. Header được **thêm** (`append`) chứ không ghi đè, để lớp nén vẫn thêm được `Accept-Encoding` của nó.
- **ETag** tính từ nội dung, nên bản Việt và bản Anh có tag khác nhau. Trình duyệt gửi tag bản Việt khi đã chuyển sang tiếng Anh thì nhận `200` với bản Anh, không bị `304` nhầm.
- **`Content-Language`** cho biết ngôn ngữ của câu trả lời.

## 8. Những chỗ làm khác bản thiết kế

- Cookie `pg_lang` chỉ có `Secure` khi `PUBLIC_BASE_URL` là `https://`. Trên Render vẫn có `Secure`; server test chạy `http://127.0.0.1` thì không, vì trình duyệt có thể từ chối cookie `Secure` gửi qua http. Ngôn ngữ đã chọn cũng không phải bí mật.
- Màn hình hẹp (dưới 480 px): header 360 px không đủ chỗ cho logo, "Cài lên điện thoại", `EN VI` và nút sáng / tối (tràn khoảng 30 đến 90 px). Trên điện thoại chỉ hiện nút của ngôn ngữ **còn lại**, và link cài app dùng nhãn ngắn "Cài app" / "Install". Link vẫn có `aria-label` đầy đủ.
- Link `EN` / `VI` không mang `lang="…"`: với font `system-ui`, Chrome trên Linux chọn font khác theo `lang`, nên chữ "VI" bị lệch kiểu so với "EN".

## Thử tay

1. Xoá trường `close` khỏi `pub static EN: Text` rồi `cargo build`. Đọc lỗi `E0063`.
2. Trong `safe_next`, thay danh sách trắng bằng `if next.starts_with('/') && !next.starts_with("//") { next } else { "/" }` (cần đổi kiểu trả về). Chạy `cargo test -p pastego i18n` để thấy test nào bắt được `/\t/evil.com`.
3. Mở trang bằng `curl -sI -H 'Cookie: pg_lang=en' http://127.0.0.1:8080/` và xem các header `Vary`, `Content-Language`, `ETag`.
