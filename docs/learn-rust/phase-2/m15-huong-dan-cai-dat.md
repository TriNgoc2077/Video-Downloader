# M15 — Trang hướng dẫn cài đặt + hoàn thiện

> Code của bài này: [`templates/install.html`](../../../templates/install.html), [`static/install.js`](../../../static/install.js), [`src/routes/pages.rs`](../../../src/routes/pages.rs) (`install`), [`templates/base.html`](../../../templates/base.html) (`{% block scripts %}`), [`scripts/lighthouse.sh`](../../../scripts/lighthouse.sh)

M15 có ít Rust mới: thêm một trang và một script riêng cho trang đó. Phần lớn công việc là **đo và sửa**: Lighthouse, vùng chạm, xê dịch layout (CLS). Bài này giải thích:

1. Phần Rust: thêm một trang chỉ cần ba thứ (struct template, handler, một dòng route), và khối `scripts` cho script riêng từng trang.
2. Cách đo: Lighthouse đo gì, đọc kết quả thế nào, và những gì nó **không** đo được.

---

## 1. Thêm một trang: ba bước

```rust
#[derive(Template)]
#[template(path = "install.html")]
pub struct InstallPage { pub layout: Layout, pub install_js_url: &'static str }

pub async fn install() -> Response {
    render(StatusCode::OK, &InstallPage { layout: Layout::new(), install_js_url: assets::url("install.js") })
}
```

```rust
.route("/huong-dan-cai-dat", get(routes::pages::install))   // trong router `pages` (có nén)
```

Mọi thứ khác dùng lại từ M10: `render` gắn CSP và header bảo mật, `base.html` lo `<head>`, header, footer. Đây là lý do plan yêu cầu layout Phase 2 "dùng lại được": các trang landing và FAQ của Phase 3 cũng chỉ cần ba bước này.

### Script riêng từng trang: `{% block scripts %}`

```jinja
<script defer src="{{ layout.app_js_url }}"></script>
{%- block scripts %}{% endblock %}
```

`base.html` để sẵn một **ô trống** sau `app.js`. `install.html` điền `<script defer src="{{ install_js_url }}">` vào đó. Trang chủ không tải `install.js`, trang hướng dẫn không phải chứa code của trang chủ (`app.js` tự thoát sớm khi không thấy form: `if (!form) return;`).

## 2. Hai hướng dẫn nằm sẵn trong HTML

Cả phần Android và iPhone đều có trong HTML server gửi về (SSR):
- Máy tìm kiếm đọc được cả hai (Phase 3 cần điều này cho SEO).
- Không có JS vẫn đọc được: `<details>`/`<summary>` tự đóng mở mà không cần JavaScript.

`install.js` chỉ làm phần "thông minh": thấy iPhone thì mở phần iPhone và đưa nó lên đầu; có sự kiện `beforeinstallprompt` (Chrome) thì hiện nút **Cài PasteGo**; đang chạy như app (`display-mode: standalone`) thì báo "đã cài".

---

## Kiến thức web: đo bằng Lighthouse

`scripts/lighthouse.sh` build bản release, chạy server, rồi chạy Lighthouse (giả lập điện thoại tầm trung + mạng 4G chậm) **3 lần mỗi trang**, lấy **trung vị** (số ở giữa). Một lần đo lẻ có thể lệch vì máy đang bận.

| Trang | Performance | Accessibility | Best Practices | SEO | Truyền tải |
|---|---|---|---|---|---|
| `/` | 100 | 100 | 100 | 100 | 27,4 KB |
| `/huong-dan-cai-dat` | 99 | 100 | 100 | 100 | 26,9 KB |

Vì sao nhanh: không web font, không thư viện JS ngoài, CSS nằm trong HTML (không chặn hiển thị), JS `defer`, mọi thứ được nén. Accessibility cũng đạt 100 ở chế độ tối (chạy thêm với `--force-dark-mode`).

### CLS: thứ Lighthouse bắt được, và cách sửa

CLS (Cumulative Layout Shift) đo việc **nội dung nhảy chỗ** sau khi đã hiện. Lần đo đầu, nút **Dán** ẩn sẵn trong HTML rồi JS mới hiện ra, làm nút "Lấy video" co lại. Cách sửa: **hiện sẵn** nút trong HTML (đa số điện thoại đọc được bộ nhớ tạm), và chỉ ẩn đi ở trình duyệt không hỗ trợ. Nguyên tắc chung: trạng thái ban đầu trong HTML phải là trạng thái **phổ biến nhất**.

### Những gì Lighthouse không đo

- **Màu chữ trên gradient**: Lighthouse không tính được độ tương phản trên `background-image`. Ta tự tính (ghi ở plan, M10).
- **Nội dung hiện sau khi bấm** (thẻ kết quả, bảng "Tải tất cả"): Lighthouse chỉ đo trang lúc vừa mở. Phần này do test Playwright lo.
- **Trang 404**: Lighthouse từ chối đo trang trả mã 404.
- **`robots.txt`**: đang rơi vào trang 404. Lighthouse coi 404 là "không có robots.txt", và SEO vẫn 100. Vì vậy chưa cần tạo file này; Phase 3 sẽ làm bản thật.

### Vùng chạm ≥ 48 px

Lighthouse chỉ đòi 24 px. Plan đặt 48 px (khuyến nghị của Android cho ngón tay), nên các nút nhỏ (nút tải trong lưới, "Chất lượng khác", lựa chọn chất lượng) được nâng lên `min-height: 48px`.

## Thử tay

1. `scripts/lighthouse.sh /`. Thêm `<link rel="stylesheet" href="https://fonts.googleapis.com/…">` vào `base.html` (CSP sẽ chặn, nhưng hãy xem Best Practices báo gì), chạy lại, rồi bỏ đi.
2. Trong `home.html`, thêm lại `hidden` vào nút Dán rồi chạy lại Lighthouse. CLS thay đổi thế nào?
3. Mở `/huong-dan-cai-dat` trong Chrome, bật giả lập iPhone (DevTools → Toggle device → iPhone), tải lại trang. Phần nào mở?
4. Tắt JavaScript (DevTools → Settings → Disable JavaScript) rồi mở trang hướng dẫn. Còn đọc được không?

## Tự kiểm tra

- Vì sao lấy trung vị của 3 lần đo chứ không lấy lần tốt nhất?
- Thêm một trang mới (ví dụ `/gioi-thieu`) cần sửa những file nào?
- Vì sao `install.js` không viết chung vào `app.js`?
- Lighthouse 100 điểm có nghĩa là trang dùng tốt trên S24 chưa? Còn thiếu gì? (Gợi ý: M16.)
