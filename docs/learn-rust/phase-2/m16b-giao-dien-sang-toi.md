# M16b — Nút giao diện sáng / tối + chạy test iPhone

> Code của bài này: [`static/theme.js`](../../../static/theme.js), [`src/assets.rs`](../../../src/assets.rs) (`THEME_JS`, `csp_hash`), [`src/security.rs`](../../../src/security.rs), [`static/app.css`](../../../static/app.css) (đầu file), [`tests/ui/specs/theme.spec.js`](../../../tests/ui/specs/theme.spec.js)

Phần bổ sung sau khi bạn thử trên S24. Trang chỉ đi theo cài đặt sáng/tối của điện thoại (`prefers-color-scheme`); máy để tối thì trang luôn tối, không có cách nào đổi. Giờ header có một nút mặt trăng / mặt trời.

---

## 1. Rust: một hàm nhỏ dùng chung cho hai hash

Trước đây chỉ CSS được inline nên hash viết thẳng trong `LazyLock`. Giờ có thêm script, nên tách ra một hàm:

```rust
pub const THEME_JS: &str = include_str!("../static/theme.js");
pub static THEME_CSP_SOURCE: LazyLock<String> = LazyLock::new(|| csp_hash(THEME_JS));

fn csp_hash(text: &str) -> String {
    format!("'sha256-{}'", STANDARD.encode(Sha256::digest(text)))
}
```

- `csp_hash` không có `pub`: chỉ code trong `assets.rs` gọi được. Bên ngoài chỉ thấy kết quả (`CSS_CSP_SOURCE`, `THEME_CSP_SOURCE`).
- CSP trở thành `script-src 'self' 'sha256-…'`. File `/static/…` vẫn chạy được, và **chỉ đúng** đoạn script inline này chạy được, sửa một ký tự là bị chặn.
- Phiên bản của service worker (`pwa.rs`) băm thêm `THEME_CSP_SOURCE`. Nếu script đổi, trang `/offline` đã cache sẽ được tải lại, vì header CSP cũ không còn khớp với script mới.
- Test `csp_hash_matches_the_inlined_style` băm đúng nội dung `<script>…</script>` trong HTML nhận được. Cách này giống CSS ở M10.

## 2. Vì sao script phải inline (không để trong `app.js`)

`app.js` là `defer`: nó chạy **sau** khi trình duyệt đã vẽ trang lần đầu. Nếu đặt việc đổi giao diện trong đó, người đã chọn "sáng" trên máy để tối sẽ thấy trang **nháy tối rồi mới sáng** ở mỗi lần mở. Một file `<script src>` không có `defer` thì tránh được nháy, nhưng chặn vẽ trang cho tới khi tải xong file (Lighthouse trừ điểm).

Script inline trong `<head>` chạy trước khi `<body>` được đọc, không tốn request nào: nó đọc `localStorage`, gắn `data-theme="light"` hoặc `"dark"` lên `<html>`, rồi trình duyệt vẽ đúng ngay lần đầu.

## 3. CSS: một bộ màu, ba cách bật

```css
@media (prefers-color-scheme: dark) {
  :root:not([data-theme="light"]) { /* màu tối */ }
}
:root[data-theme="dark"] { /* màu tối, y hệt */ color-scheme: dark; }
:root[data-theme="light"] { color-scheme: light; }
```

- Không chọn gì: đi theo điện thoại như trước.
- Chọn sáng trên máy tối: `:not([data-theme="light"])` tắt khối tối.
- Chọn tối trên máy sáng: khối `[data-theme="dark"]` bật màu tối.

Bộ màu tối phải viết **hai lần**, vì CSS không có cách gộp "media query **hoặc** selector" trong một rule. Khi nén br, phần lặp gần như không tốn thêm byte. Hàm `light-dark()` của CSS tránh được việc lặp, nhưng iOS dưới 17.5 không hiểu và sẽ mất **toàn bộ** màu, nên chưa dùng.

`color-scheme` báo cho trình duyệt biết thanh cuộn, ô nhập và nút mặc định nên vẽ sáng hay tối.

**Icon không nháy:** icon nào hiện ra cũng do CSS quyết định (`--moon` / `--sun` nằm trong cùng các khối màu), không phải JS. Như vậy icon luôn khớp với giao diện, kể cả trước khi script kịp gắn `aria-pressed`.

## 4. JS: không có lựa chọn "Tự động" riêng

Bấm nút là chuyển sang giao diện ngược lại. Nếu giao diện vừa chọn **trùng với điện thoại**, script **xoá** lựa chọn đã lưu, nên trang lại tự đi theo điện thoại. Vì vậy chỉ cần một nút, không cần bảng 3 lựa chọn, và không ai bị "kẹt" ở một giao diện.

- `aria-pressed="true"` nghĩa là "Giao diện tối" đang bật. Trình đọc màn hình đọc là "nút bật tắt, đang bật".
- Thanh màu của trình duyệt / app đã cài (`<meta name="theme-color">`) cũng đổi theo.
- Nếu `localStorage` bị chặn (chế độ riêng tư nghiêm ngặt), lựa chọn chỉ giữ trong trang đang mở.
- Hai tab: sự kiện `storage` báo tab kia cập nhật theo.

## 5. Test iPhone (WebKit)

Sau khi cài thư viện hệ thống, 22/30 test WebKit lỗi cùng một kiểu: API giả (`page.route`) không chặn được request, request đi thẳng vào server thật. Lý do: trên WebKit, khi service worker đã điều khiển trang (`clients.claim()`), Playwright **không thấy** request của trang nữa, kể cả các request mà service worker để đi thẳng như `/api`. Đây là giới hạn của công cụ test, không phải lỗi của app: Safari thật vẫn gửi `/api` ra mạng bình thường.

Sửa: project `iphone` chặn service worker (`serviceWorkers: 'block'`). Hai test của service worker không dùng API giả, nên tự bật lại bằng `test.use({ serviceWorkers: 'allow' })` và giờ chạy được cả trên WebKit (trước đây bị bỏ qua vì tưởng WebKit không có service worker).

Kết quả: WebKit 29/30. Ca bỏ qua là ca hướng dẫn Android, đúng như dự định.

---

## Thử tay

1. Trên S24 (máy để tối): bấm mặt trời, trang sáng lên, thanh trạng thái cũng sáng. Mở trang "Cài lên điện thoại": vẫn sáng, không nháy tối.
2. Bấm lại (mặt trăng): trang tối, và từ giờ lại đi theo điện thoại. Thử đổi máy sang sáng trong Cài đặt: trang sáng theo.
3. Trong DevTools → Application → Local Storage: xem khoá `pg-theme` xuất hiện / biến mất.

## Tự kiểm tra

- Nếu bỏ hash của script khỏi CSP, chuyện gì xảy ra với nút? Và với lần mở trang tiếp theo?
- Vì sao `:root:not([data-theme="light"])` thắng được `:root` dù cùng nằm trong một file?
- Vì sao chọn "giao diện giống điện thoại" thì xoá khoá đã lưu, mà không lưu luôn giá trị đó?
