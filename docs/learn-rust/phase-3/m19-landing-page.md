# M19 — Landing page theo nền tảng

> Code của bài này: [`templates/_tool.html`](../../../templates/_tool.html), [`templates/landing.html`](../../../templates/landing.html), [`templates/landing/`](../../../templates/landing/), [`src/routes/pages.rs`](../../../src/routes/pages.rs) (`Tool`, `TikTokPage`…), [`tests/landing_test.rs`](../../../tests/landing_test.rs)

Ba trang `/tai-video-tiktok`, `/tai-video-instagram`, `/tai-video-facebook`: công cụ dán link **ngay màn hình đầu**, rồi hướng dẫn và câu hỏi **riêng** của từng app. Bài này giải thích:

1. Dùng lại một khối HTML ở nhiều trang: askama `include`, và kế thừa hai tầng `extends`.
2. Gom các trường của công cụ vào một struct `Tool`, struct update syntax `..Self::new()`.
3. Kiến thức web: nghiên cứu từ khoá không có số liệu, "nội dung mỏng", hứa đúng điều đã kiểm.

---

## 1. `include` và `extends` hai tầng

Trước M19, ô dán + vùng kết quả + `<template>` + khối chữ JSON nằm trong `home.html`. Giờ chúng ở `_tool.html`, và trang nào cần thì:

```jinja
{% include "_tool.html" %}
```

`include` chèn template kia **ngay tại chỗ**, dùng chung biến của trang đang dựng. Vì vậy `_tool.html` viết `{{ tool.placeholder }}`, và struct nào include nó phải có trường `tool`. Nếu thiếu, askama báo lỗi **lúc biên dịch** (`no field tool on type …`), không phải lúc chạy.

Ba landing page cùng một khung, nên có thêm một tầng:

```
base.html            ← <head>, header, footer
 └─ landing.html     ← hero (h1 + lede + công cụ) + khung hướng dẫn
     └─ landing/tiktok.html   ← chỉ điền các block: h1, lede, owner, guide, others
```

`landing.html` vừa **điền** block `content` của `base.html`, vừa **mở** block mới (`{% block guide %}`) cho tầng dưới điền. Mỗi trang con chỉ chứa nội dung của nó.

## 2. Struct `Tool`, và `..Self::new()`

```rust
pub struct Tool {
    pub config_json: String,
    pub prefill: String,
    pub autostart: bool,
    pub notice: Option<&'static str>,
    pub placeholder: &'static str,
    pub example: &'static str,
}

pub fn for_platform(placeholder: &'static str, example: &'static str) -> Self {
    Self { placeholder, example, ..Self::new() }
}
```

- Trước đây `HomePage` có 4 trường riêng cho công cụ. Gom vào `Tool` thì trang chủ, `/share` và 3 landing page đều chỉ cần **một** trường `tool: Tool`.
- `Self { placeholder, example, ..Self::new() }`: **struct update syntax** (đã gặp `..Config::default()` trong test). Ghi hai trường, còn lại lấy từ `Self::new()`. `placeholder` đứng một mình là cách viết tắt của `placeholder: placeholder`.
- Trong `share`: `let tool = &mut page.tool;` mượn **có thể sửa** một trường của `page`, rồi `tool.prefill = …`. Mượn một trường không khoá cả `page`: compiler theo dõi từng trường riêng.

## 3. Test "nội dung có ích"

`platform_pages_have_enough_text_of_their_own` bỏ thẻ HTML, `<script>`, `<template>`, `<dialog>`, đếm **chữ người đọc thấy** trong `<main>`:

- mỗi trang ≥ 300 chữ (thực tế: TikTok 555, Instagram 508, Facebook 452);
- ≥ 150 chữ không có trên trang chủ;
- hai landing page không chung quá 80% từ vựng.

`replace_range(i..j, " ")` thay một đoạn của `String` tại chỗ. Vòng `while let Some(i) = main.find(open)` lặp tới khi hết thẻ cần bỏ.

---

## Kiến thức web

### Nghiên cứu từ khoá khi không có số liệu
Số lượt tìm kiếm cần Google Keyword Planner (phải có tài khoản quảng cáo). Thay vào đó, M19 dùng **gợi ý tự động** của Google (`suggestqueries.google.com`, `hl=vi`, `gl=vn`), là những gì người Việt hay gõ nhất:

- "tải video tiktok …" → *miễn phí, ko logo, không có logo hình mờ watermark, hd, sang mp3*.
- "tải video instagram …" → *miễn phí, ở chế độ riêng tư, trên máy tính*; "tải reel instagram về máy"; "tải ảnh instagram chất lượng cao".
- "tải video facebook …" → *1080p 2k 4k, về điện thoại hd, về máy miễn phí*; "tải reels facebook".

Kết luận: slug giữ như system-design §10 (`/tai-video-tiktok`…). Tiêu đề TikTok có "không logo" (gợi ý đứng thứ 2). Instagram nêu "Reels và ảnh", Facebook nêu "về điện thoại". Sau Phase 4, Search Console cho số liệu thật để chỉnh.

### Hứa đúng điều đã kiểm
Gợi ý tìm kiếm có "hd", "4k", "mp3", "riêng tư". Trang **không** dùng những chữ đó khi chưa đúng:

- "HD" → "chất lượng cao" (đã chốt với bạn).
- "nhạc TikTok MP3": chỉ bài **ảnh** có nhạc nền riêng; trang nói rõ video thì nhạc nằm trong file video.
- Story Instagram: chưa thử ở Phase 0 và thường cần đăng nhập → ghi "thường không lấy được".
- Riêng tư: ghi rõ không tải được, và vì sao.

Hứa sai làm người dùng thất vọng và quay lại tìm trang khác, tức là kết quả tìm kiếm tệ hơn chứ không tốt hơn.

### Nội dung mỏng, trùng lặp
Ba trang "tải video X" sinh từ một mẫu chữ, chỉ thay tên nền tảng, là kiểu Google coi là **nội dung mỏng**. Vì vậy mỗi trang có hướng dẫn lấy link **của app đó** (máy bay giấy của Instagram, mũi tên cong của TikTok, `fb.watch` của Facebook), danh sách được / không được riêng, và câu hỏi riêng. Test ở trên giữ cho điều này không bị phá dần.

---

## Thử tay

1. Xoá trường `tool` khỏi `TikTokPage`, chạy `cargo build`: đọc lỗi askama chỉ ra dòng nào của `_tool.html` cần trường đó.
2. Đổi `placeholder` của trang Instagram trong `render_site_page`, chạy `cargo test --test landing_test`.
3. Thêm một câu hỏi `<details class="qa" id="…">` vào `landing/facebook.html`, mở `/tai-video-facebook#…` trên trình duyệt: câu hỏi có `id` thì chia sẻ được link thẳng tới nó.
