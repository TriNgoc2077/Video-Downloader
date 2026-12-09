# M33 — Trang riêng cho YouTube và X

File liên quan: [`src/site.rs`](../../../src/site.rs) (danh sách trang `PAGES`), [`src/routes/pages.rs`](../../../src/routes/pages.rs) (`YouTubePage`, `XPage`, `render_site_page`), [`templates/landing/youtube.html`](../../../templates/landing/youtube.html), [`templates/landing/x.html`](../../../templates/landing/x.html), [`tests/landing_test.rs`](../../../tests/landing_test.rs). Kế hoạch: [phase-5-plan.md §5.4](../../phases/phase-5-plan.md).

## 1. Một danh sách, nhiều nơi dùng

Thêm một trang chỉ cần thêm một mục `Page { … }` vào `site::PAGES`. Từ danh sách đó, server tự:
- tạo route (lúc khởi động, `lib.rs` lặp qua `PAGES`),
- render sẵn trang vào bộ nhớ đệm (`page_cache.rs`),
- đưa link vào footer (theo `footer: Some(FooterGroup::Platforms)`),
- đưa vào `sitemap.xml`.

Đây là ý **"một nguồn sự thật"** (single source of truth): chỉ một chỗ khai báo, mọi chỗ khác đọc từ đó, nên không có chuyện thêm route mà quên footer.

## 2. `match` trên `&str` và nhánh `panic!`

```rust
match page.path {
    site::YOUTUBE => YouTubePage { layout, tool: Tool::for_platform(…) }.render(),
    site::X => XPage { … }.render(),
    other => panic!("no template for site page {other:?}"),
}
```

`site::YOUTUBE` là một `const`, nên dùng được làm mẫu trong `match`. Nhánh cuối `panic!` bắt lỗi của chính mình: thêm trang vào `PAGES` mà quên viết nhánh render thì server **không khởi động được** (bộ nhớ đệm render mọi trang lúc khởi động). Test nào cũng khởi động server, nên lỗi lộ ra ngay khi chạy `cargo test`, không đợi tới lúc có người mở trang.

## 3. Template kế thừa (askama `extends`)

`youtube.html` chỉ điền các `{% block %}` (tiêu đề, đoạn mở đầu, hướng dẫn, hỏi đáp). Khung chung (ô nhập ở màn hình đầu, mục "Tải từ nền tảng khác") nằm ở `landing.html`. Askama kiểm template **lúc biên dịch**: gõ sai tên biến là `cargo build` báo lỗi.

## 4. Test tự áp vào trang mới

`tests/landing_test.rs` chỉ cần thêm hai dòng vào mảng `LANDINGS`. Kiểu của mảng là `[(&str, &str); 5]`: số 5 là một phần của kiểu, nên thêm phần tử mà quên sửa số là lỗi biên dịch. Các test sẵn có kiểm luôn hai trang mới: có ô nhập, đủ 300 chữ và 150 chữ riêng, không giống trang khác quá 80%, link qua lại giữa các trang nền tảng.

## Thử tay

1. Xoá nhánh `site::X => …` trong `render_site_page` rồi chạy `cargo test --test landing_test`. Đọc thông báo `panic`.
2. Đổi `5` trong `LANDINGS` thành `4` và xem compiler nói gì.
