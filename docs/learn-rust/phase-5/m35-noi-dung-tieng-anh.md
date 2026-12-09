# M35 — Nội dung dài bằng tiếng Anh

File liên quan: [`templates/en/`](../../../templates/en/) (trang chủ, FAQ, hướng dẫn cài, 5 trang nền tảng), [`src/routes/pages.rs`](../../../src/routes/pages.rs) (macro `page_in_both_languages!`), [`tests/i18n_test.rs`](../../../tests/i18n_test.rs) (hai test cuối). Kế hoạch: [phase-5-plan.md §5.6](../../phases/phase-5-plan.md), D35.

## 1. Một enum, mỗi biến thể một template

askama cho đặt `#[template(path = …)]` lên **từng biến thể** của enum:

```rust
#[derive(Template)]
pub enum FaqPage {
    #[template(path = "faq.html")]
    Vi { layout: Layout },
    #[template(path = "en/faq.html")]
    En { layout: Layout },
}
```

`FaqPage::En { layout }.render()` dùng `en/faq.html`. Trong template, trường của biến thể gọi thẳng bằng tên (`layout.t.paste`), như với struct. Cả hai template đều được kiểm lúc biên dịch.

Vì sao không phải `{% if layout.lang.is_en() %} … {% else %} … {% endif %}` trong một file? Vì mỗi bản được viết tự nhiên, không bị trộn câu Việt với câu Anh trong cùng một file. Bản tiếng Anh `extends` cùng khung (`base.html`, `landing.html`) nên header, ô nhập, footer chỉ viết một lần.

## 2. `macro_rules!`: viết khuôn một lần cho 8 trang

8 trang có cùng hình dạng (hai biến thể, cùng các trường, một hàm `new` chọn biến thể theo `layout.lang`). Thay vì chép 8 lần, mình viết một **macro** (khuôn sinh code lúc biên dịch):

```rust
macro_rules! page_in_both_languages {
    ($(#[$doc:meta])* $name:ident, $vi:literal, $en:literal $(, $field:ident: $ty:ty)* $(,)?) => { … };
}

page_in_both_languages!(TikTokPage, "landing/tiktok.html", "en/landing/tiktok.html", tool: Tool);
page_in_both_languages!(FaqPage, "faq.html", "en/faq.html");
```

Đọc phần khớp mẫu:
- `$name:ident`: một tên (`TikTokPage`).
- `$vi:literal`: một chuỗi (`"landing/tiktok.html"`).
- `$(, $field:ident: $ty:ty)*`: lặp **0 hoặc nhiều lần** `, tên: Kiểu`. Phía sinh code, `$(, $field: $ty)*` lặp lại đúng chừng đó lần.
- `$(#[$doc:meta])*`: cho phép đặt `/// chú thích` trước tên.

Macro chạy **trước** khi compiler kiểm kiểu, nên lỗi trong code nó sinh ra vẫn bị báo bình thường.

Hàm `new` mà macro sinh ra là nơi **duy nhất** chọn ngôn ngữ cho các trang này:

```rust
match layout.lang {
    Lang::Vi => Self::Vi { layout, tool },
    Lang::En => Self::En { layout, tool },
}
```

Thêm một ngôn ngữ thứ ba vào `enum Lang` mà quên chỗ này thì `match` báo thiếu nhánh (Rust bắt `match` phải đủ mọi trường hợp).

## 3. Hai test giữ hai bản khớp nhau

- `english_pages_hold_no_vietnamese`: trong `<main>` và phần `<head>` mà người đọc thấy (tiêu đề, mô tả, JSON-LD) của bản tiếng Anh không có chữ có dấu tiếng Việt.
- `both_languages_have_the_same_anchors`: danh sách `id="…"` của hai bản phải **trùng nhau theo đúng thứ tự**. `app.js` và trang lỗi trỏ tới `/cau-hoi-thuong-gap#link-het-han`; nếu bản tiếng Anh đặt `id` khác thì link "Learn more" mở trang nhưng không mở đúng câu trả lời.

## Thử tay

1. Đổi `id="link-het-han"` trong `templates/en/faq.html` thành `id="link-expired"` rồi chạy `cargo test --test i18n_test`.
2. Thêm `, so: u32` vào cuối dòng `page_in_both_languages!(FaqPage, …)` rồi `cargo build`. Compiler báo chỗ gọi `FaqPage::new(layout)` thiếu một đối số: hàm `new` do macro sinh ra đã có thêm tham số `so`.
