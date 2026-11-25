# M11 — Trang chủ, luồng phân tích, dán nguyên tin nhắn

> Code của bài này: [`src/platform.rs`](../../../src/platform.rs) (`extract_url`), [`src/routes/api.rs`](../../../src/routes/api.rs) (trường `url`), [`src/cache.rs`](../../../src/cache.rs) (`expand`), [`src/error.rs`](../../../src/error.rs) (`NO_LINK_FOUND`), [`static/app.js`](../../../static/app.js), [`templates/home.html`](../../../templates/home.html), [`tests/extract_test.rs`](../../../tests/extract_test.rs), [`tests/ui/`](../../../tests/ui/)

M11 cho phép dán cả một tin nhắn như `xem này https://vt.tiktok.com/ZS…/ hài quá 😂`: server tự tìm link. Bài này giải thích:

1. Phần Rust: tách chuỗi bằng iterator, `find_map`, cắt `&str` an toàn với UTF-8, đổi chữ ký hàm để giữ được giá trị cần trả về.
2. Phần web: cách trang gọi API, các trạng thái lỗi, test giao diện bằng Playwright với API giả.

---

## 1. `extract_url`: một chuỗi iterator

```rust
pub fn extract_url(text: &str) -> Result<NormalizedUrl, AppError> {
    let text = prefix_at_char_boundary(text.trim(), MAX_MESSAGE_LEN);
    if let Some(link) = url_candidates(text).find_map(|c| normalize(c).ok()) {
        return Ok(link);
    }
    ...
}
```

Đọc từ trái sang phải: lấy các **ứng viên** → thử `normalize` từng cái → dừng ở cái **đầu tiên** thành công.

- `find_map(f)`: gọi `f` cho từng phần tử. Khi `f` trả `Some(x)` lần đầu thì dừng và trả `Some(x)`. Nó gộp `.map(f).find(...)` làm một và **lười** (lazy): link nằm ở đầu tin nhắn thì phần sau không bị xử lý.
- `.ok()` đổi `Result<T, E>` thành `Option<T>`, bỏ lỗi đi. Ở đây ta không cần biết vì sao một ứng viên hỏng, chỉ cần cái đúng đầu tiên.
- Mọi kiểm tra an toàn (whitelist, chặn IP, chặn cổng…) vẫn nằm trong `normalize` (M2). `extract_url` chỉ **tìm**, nên không thể "lách" whitelist qua đường tin nhắn.

### Ứng viên: `split` với một closure

```rust
fn url_candidates(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !is_url_char(c)).filter_map(|run| { ... })
}
```

- `split` nhận cả **closure** làm "dấu phân cách": mọi ký tự không thể nằm trong URL (khoảng trắng, chữ có dấu, emoji) đều cắt chuỗi. `"xem này https://…/ hài"` thành `"xem"`, `"n"`, `"y"`, `"https://…/"`, `"h"`, `"i"`.
- Kiểu trả về `impl Iterator<Item = &str>` nghĩa là "một iterator nào đó trả ra `&str`". Ta không phải viết tên kiểu thật (rất dài: `FilterMap<Split<…>, …>`).
- Các `&str` trả ra **mượn** từ `text`, không chép chuỗi nào. Compiler tự hiểu chúng sống không lâu hơn `text` (lifetime elision, M3).

### Cắt chuỗi đúng chỗ: `is_char_boundary`

`&text[..n]` cắt theo **byte**. Chữ "ệ" chiếm 3 byte; cắt vào giữa chữ thì Rust **panic** (dừng chương trình) chứ không tạo chuỗi UTF-8 hỏng:

```rust
let mut end = max;
while !text.is_char_boundary(end) {
    end -= 1;            // lùi về đầu ký tự
}
&text[..end]
```

Test `cutting_inside_a_multibyte_character_does_not_panic` cố tình đặt giới hạn rơi vào giữa chữ "ệ".

### Bỏ dấu câu ở cuối: `loop` + `let else`

`trim_punctuation` bỏ dần ký tự cuối khi đó là `.`, `,`, `!`… hoặc `)` **thừa**. Ví dụ `(https://…/p/X/)` bỏ `)` vì link không mở ngoặc nào. Cách đếm: `run.matches('(').count() < run.matches(')').count()`.

`let Some(last) = run.chars().last() else { return run; };` là **let-else** (đã gặp ở M3): lấy được ký tự cuối thì dùng, chuỗi rỗng thì thoát luôn.

## 2. Giữ lại giá trị để trả về: đổi chữ ký hàm

Trước đây `ShortLinkCache::resolve(input: &str)` làm cả hai việc: chuẩn hoá rồi mở link rút gọn. Bây giờ API cần trả về **link đã tách ra** (trước khi mở) trong trường `url`, nên hai bước được tách ra:

```rust
let found = platform::extract_url(text)?;                               // link trong tin nhắn
let url = state.short_links.expand(found.clone(), &state.redirects).await?;  // link thật
...
build_response(&info, &found, state)   // url: found.to_string()
```

- `expand` nhận `NormalizedUrl` thay vì `&str`. Kiểu dữ liệu **chứng minh** link đã qua kiểm tra (M2): không thể gọi `expand` với một chuỗi chưa qua kiểm tra.
- `found.clone()`: `expand` lấy quyền sở hữu, mà ta vẫn cần `found` ở dưới, nên đưa cho nó một bản sao.

## 3. Mã lỗi mới và một hành vi đổi có chủ đích

- `NO_LINK_FOUND` (400): "Không tìm thấy link Instagram, Facebook hoặc TikTok trong nội dung đã dán." Plan ghi là dùng `INVALID_URL`, nhưng mỗi mã chỉ có **một** câu thông báo (`user_message`), nên cần mã riêng.
- Văn bản **có khoảng trắng** được coi là tin nhắn. Vì thế `"not a link"` trước trả `INVALID_URL`, nay trả `NO_LINK_FOUND`; test được sửa theo. Văn bản **một chữ** (chỉ một link) vẫn trả đúng lỗi như Phase 1, ví dụ link YouTube vẫn là `UNSUPPORTED_PLATFORM`.
- Giới hạn: body `/api/resolve` nâng từ 4 KB lên **16 KB**. Ô nhập trên trang giới hạn 4000 ký tự, tiếng Việt tối đa khoảng 12 KB. Server chỉ tìm trong **12 KB đầu** (`MAX_MESSAGE_LEN`).

---

## Kiến thức web

### `<template>` + `textContent`: hiển thị dữ liệu lạ an toàn

Thẻ kết quả, hộp lỗi, khung chờ đều là `<template>` trong HTML. JS nhân bản (`cloneNode`) rồi điền dữ liệu bằng `textContent`. Tiêu đề video chứa `<img onerror=…>` vì thế chỉ hiện ra như chữ. Không bao giờ dùng `innerHTML` với dữ liệu từ API. Đây là lớp chắn thứ nhất; CSP (M10) là lớp thứ hai: kể cả có lọt thì script cũng không chạy.

### Văn bản giao diện nằm trong trang, không nằm trong JS

```html
<script type="application/json" id="pg-text">{ "busy": "Đang phân tích…", … }</script>
```

`type="application/json"` nghĩa là trình duyệt **không chạy** khối này (CSP không chặn nó), JS chỉ đọc bằng `JSON.parse`. Vì vậy mọi câu chữ tiếng Việt đều nằm trong template, và Phase 5 chỉ cần tách khối này ra `locales/`.

### Huỷ request: `AbortController`

Mỗi lần phân tích tạo một `AbortController`:
- Quá 40 giây thì `abort()` và báo "Xử lý quá lâu".
- Người dùng dán link mới trong lúc đang chờ thì request cũ bị huỷ, kết quả cũ (nếu về muộn) bị bỏ qua (`controller !== inflight`).

### `429` + `Retry-After`

Khi bị giới hạn tốc độ, server gửi `Retry-After: <giây>` (M8). Trang đếm ngược theo số đó và khoá nút. Người dùng không bấm lại vô ích, cũng không tốn thêm lượt.

### Test giao diện: Playwright với API giả

`tests/ui/` chạy **server thật** (template, CSP, file tĩnh thật), nhưng `/api/resolve` và ảnh CDN được **giả** bằng `page.route(...)`. Nhờ vậy test nhanh, không gọi TikTok, và tạo được mọi tình huống: mất mạng (`route.abort('internetdisconnected')`), `429`, `503`… Hàm `cspGuard` gắn trình nghe sự kiện `securitypolicyviolation` **trước khi** trang chạy, rồi kiểm tra cuối test rằng không có vi phạm CSP nào.

```bash
cd tests/ui && npm install && npx playwright install chromium
npx playwright test --project=android --project=desktop
```

## Thử tay

1. `cargo test --test extract_test`. Thêm một ca của riêng bạn vào bảng `FOUND`, ví dụ một tin nhắn Zalo thật bạn hay nhận. Có chạy không?
2. Trong `trim_punctuation`, xoá dòng `')' => unbalanced('('),` rồi chạy lại test. Ca nào đỏ, và vì sao?
3. `cargo run`, mở trang, dán `xem https://youtube.com/x và https://www.tiktok.com/@a/video/1`. Dòng "Đã lấy link" hiện gì? (Không có mạng tới TikTok thì sẽ báo lỗi, nhưng hãy xem request trong DevTools → Network.)
4. Đổi `MAX_MESSAGE_LEN` thành `10`. Test nào đỏ? Đọc thông báo lỗi.

## Tự kiểm tra

- Vì sao `extract_url` gọi `normalize` cho từng ứng viên thay vì tự kiểm tra tên miền?
- `find_map` khác `filter_map(...).next()` ở điểm nào? (Gợi ý: kết quả giống nhau; hãy nghĩ xem cách nào đọc dễ hơn.)
- Vì sao JS kiểm tra nhanh "có chữ tiktok.com / instagram.com… không" nhưng **không** tự tách link?
- Nếu bỏ `controller !== inflight`, chuyện gì xảy ra khi dán hai link liên tiếp và link đầu trả về chậm hơn?
