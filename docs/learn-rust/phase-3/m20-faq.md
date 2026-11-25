# M20 — FAQ và liên kết nội bộ

> Code của bài này: [`templates/faq.html`](../../../templates/faq.html), [`static/app.js`](../../../static/app.js) (`FAQ_LINKS`, `openLinkedAnswer`), [`src/routes/pages.rs`](../../../src/routes/pages.rs) (`faq_anchor`, `ErrorPage::more`), [`tests/faq_test.rs`](../../../tests/faq_test.rs)

M20 ít Rust mới. Bài này giải thích:

1. `match` trả `Option<&'static str>` với nhiều mẫu gộp bằng `|`, và `Option::map` + `format!`.
2. Test **chéo ngôn ngữ**: Rust đọc bảng trong `app.js` và kiểm từng `id` có trong FAQ.
3. Kiến thức web: `<details>` + `id`, mở câu trả lời theo `#…`, vì sao không dùng JSON-LD `FAQPage`, liên kết nội bộ.

---

## 1. Lỗi nào dẫn tới câu nào

```rust
fn faq_anchor(code: ErrorCode) -> Option<&'static str> {
    match code {
        ErrorCode::TokenExpired | ErrorCode::InvalidToken => Some("link-het-han"),
        ErrorCode::TooManyDownloads | ErrorCode::RateLimited => Some("qua-nhieu-luot"),
        …
        _ => None,
    }
}

error_page.more = faq_anchor(code).map(|id| format!("{}#{id}", site::FAQ));
```

- `A | B =>`: một nhánh cho nhiều mẫu. `_ => None` bắt mọi mã còn lại. Thêm một `ErrorCode` mới thì nó tự rơi vào `None` (không có link), không làm hỏng gì.
- `Option::map` chỉ chạy closure khi có giá trị: `Some("link-het-han")` → `Some("/cau-hoi-thuong-gap#link-het-han")`, `None` → `None`. Không cần `if let`.
- `format!("{}#{id}", site::FAQ)`: trộn đối số theo vị trí (`{}`) và biến viết thẳng trong chuỗi (`{id}`).

Template đọc nó như ở M14: `{%- if let Some(more) = more %} … {%- endif %}`.

## 2. Test chéo Rust ↔ JavaScript

`app.js` có bảng `FAQ_LINKS = { INVALID_URL: 'khong-tim-thay-link', … }`. Nếu ai đó đổi `id` trong `faq.html` mà quên bảng, nút "Xem thêm" dẫn tới chỗ không có gì. `error_messages_link_to_answers_that_exist`:

```rust
let script = include_str!("../static/app.js");
let table = &script[script.find("const FAQ_LINKS = {").unwrap()..];
let table = &table[..table.find("};").unwrap()];
let targets: Vec<&str> = table.split(": '").skip(1)
    .map(|rest| &rest[..rest.find('\'').unwrap()])
    .collect();
```

Cắt chuỗi bằng **slice theo vị trí byte** (`&s[a..b]`): `find` trả vị trí byte, nên cắt ở đó luôn đúng ranh giới ký tự UTF-8. Mỗi phần tử của `targets` **mượn** từ `script` (`&str`), không sao chép. Ở đây được vì `include_str!` cho chuỗi `'static`.

Cách này "mong manh" (phụ thuộc cách viết bảng trong JS). Đổi lại nó đơn giản và báo lỗi rõ. Có thêm `assert!(targets.len() >= 8)` để nếu cách viết đổi và test không tìm thấy gì thì nó **đỏ**, không xanh oan.

---

## Kiến thức web

### `<details id="…">`: câu hỏi chia sẻ được, không cần JS
Mỗi câu là `<details class="qa" id="link-het-han"><summary>…</summary><p>…</p></details>`. Trình duyệt tự đóng mở. Có `id` thì gửi được link thẳng tới câu đó: `/cau-hoi-thuong-gap#link-het-han`.

Điều hướng tới `#id` nằm **trong** một `<details>` đang đóng: Chrome tự mở ra, trình duyệt khác chưa chắc. `openLinkedAnswer()` trong `app.js` (có trên mọi trang) mở nó khi trang tải và khi `hashchange`. Kiểm `target instanceof HTMLDetailsElement` để không làm gì với các `id` khác (tiêu đề nhóm).

`summary { display: flex }` làm mất dấu tam giác mặc định. Người dùng không thấy là bấm được, nên CSS thêm `+` / `−` bằng `::after`, đổi theo `[open]`.

### Không dùng JSON-LD `FAQPage`
Từ 2023 Google chỉ hiện kết quả dạng "câu hỏi thường gặp" cho trang chính phủ và y tế có uy tín. Thêm `FAQPage` không đem lại gì và là thêm một chỗ phải giữ khớp với nội dung. Test kiểm trang **không** có nó.

### Liên kết nội bộ
Google tìm trang mới chủ yếu qua link. Một trang không có link nào trỏ tới ("mồ côi") khó được tìm thấy và bị coi là ít quan trọng. Sau M20:

- Footer (mọi trang) có cả ba nhóm: Tải video · Trợ giúp · Thông tin.
- Trang chủ → 3 landing page; landing page ↔ nhau; FAQ ↔ hướng dẫn cài; FAQ → các trang pháp lý.
- Thông báo lỗi trong app (và trang lỗi khi mở link tải hỏng) → câu FAQ tương ứng.

Playwright `every internal link on every page answers 200, and every #anchor exists` đi qua mọi trang trong sitemap, bấm theo mọi link nội bộ.

---

## Thử tay

1. Đổi `id="bai-rieng-tu"` trong `faq.html` thành `id="rieng-tu"`, chạy `cargo test --test faq_test`: test chỉ ra `app.js links to #bai-rieng-tu, not in the FAQ`.
2. Mở `/cau-hoi-thuong-gap#mo-file-zip` trên Safari (hoặc Playwright `--project=iphone`): câu đó tự mở.
3. Mở `/dl/abc` trong trình duyệt: trang lỗi có link "Vì sao, và cách khắc phục".
