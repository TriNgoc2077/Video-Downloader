# M13 — "Lưu vào Ảnh" & "Tải tất cả"

> Code của bài này: [`static/save.js`](../../../static/save.js), [`static/app.js`](../../../static/app.js) (`withSave`, `refreshLinks`, `applyFresh`), [`src/routes/pages.rs`](../../../src/routes/pages.rs) (`HomePage::new`, `script_json`), [`templates/home.html`](../../../templates/home.html) (`<dialog id="save-all">`), [`tests/ui/specs/save.spec.js`](../../../tests/ui/specs/save.spec.js)

M13 chủ yếu là JavaScript: lưu video và ảnh **thẳng vào app Ảnh / Thư viện**, và tải cả bài nhiều file. Phần Rust nhỏ nhưng có một điểm an toàn đáng nhớ. Bài này giải thích:

1. Phần Rust: `impl Default` + constructor, `serde_json::json!`, chèn JSON vào HTML an toàn.
2. Phần web: Web Share API với file, "lượt bấm" (user activation), đọc dần response để có thanh tiến độ, import động, `<dialog>`.

---

## 1. JSON trong `<script>`: vì sao phải thay `<`

`save.js` có tên file chứa hash (`/static/save.3c1f….js`), nên JS không viết cứng được đường dẫn. Server chèn đường dẫn vào trang:

```rust
let config = serde_json::json!({ "saveJs": assets::url("save.js") });
Self { layout: Layout::new(), config_json: script_json(&config) }
```

- `json!` là macro dựng một `serde_json::Value` bằng cú pháp giống JSON. Tiện cho những object nhỏ không đáng tạo struct riêng.
- Template in `{{ config_json|safe }}`, tức là **không escape** (escape HTML sẽ biến `"` thành `&#34;`, làm hỏng JSON).

Vấn đề: JSON cho phép chuỗi `"</script>"`, nhưng bộ đọc HTML thấy `</script>` thì **đóng thẻ ngay**, phần sau trở thành HTML. Hôm nay giá trị chỉ là đường dẫn của ta. Sau này ai đó thêm một giá trị lấy từ người dùng vào đây thì sẽ thành lỗ hổng XSS. `script_json` chặn từ gốc:

```rust
pub fn script_json(value: &serde_json::Value) -> String {
    value.to_string().replace('<', "\\u003c")
}
```

`<` là cách JSON viết ký tự `<`: `JSON.parse` vẫn đọc ra đúng chuỗi cũ, nhưng trong HTML không còn dấu `<` nào. Test `script_json_cannot_close_the_script_element` kiểm cả hai điều đó.

## 2. `HomePage::new()` + `impl Default`

```rust
impl HomePage {
    pub fn new() -> Self { … }
}
impl Default for HomePage {
    fn default() -> Self { Self::new() }
}
```

Quy ước Rust: kiểu nào có `new()` không tham số thì nên có luôn `Default`. Clippy nhắc điều này (`new_without_default`). `Layout` ở M10 cũng làm vậy.

---

## Kiến thức web

### Web Share API với file

```js
navigator.canShare({ files: [file] })   // máy có chia sẻ được file này không?
await navigator.share({ files: [file] }) // mở bảng chia sẻ của hệ điều hành
```

Trên Android và iPhone, bảng chia sẻ có mục **"Lưu video" / "Lưu ảnh"**. File vào thẳng Thư viện, không qua thư mục Tải xuống. Muốn vậy, file phải nằm **trong bộ nhớ** trình duyệt trước, nên `save.js` tải file bằng `fetch()` rồi tạo `new File(chunks, name, { type })`.

- Tên file đọc từ header `Content-Disposition`. Ta ưu tiên dạng `filename*=UTF-8''…` để giữ tên tiếng Việt (M4).
- Nhạc (MP3) không vào được app Ảnh, nên "Lưu vào Ảnh" bỏ qua nhạc nền. "Tải lần lượt" thì có tải nhạc.
- Máy không hỗ trợ (đa số máy tính, Firefox) thì không có nút "Lưu vào Ảnh" và không có lựa chọn Ảnh trong bảng.

### "Lượt bấm" (user activation): vì sao phải bấm 2 lần

Trình duyệt chỉ cho `navigator.share()` chạy **ngay sau** một lần người dùng bấm, để trang không tự bật bảng chia sẻ. iOS Safari đặc biệt chặt: tải một file vài chục MB mất vài giây, và quyền "vừa bấm" hết hạn trước khi tải xong. Vì vậy luồng luôn có 2 bước, trên mọi máy:

1. Bấm "Lưu vào Ảnh": tải file, nút hiện "Đang chuẩn bị 45%".
2. Nút đổi thành "Bấm để lưu vào Ảnh". Lần bấm này mới gọi `share()`, nên vẫn còn "lượt bấm".

### Đọc dần response để có tiến độ

```js
const reader = res.body.getReader();
for (;;) {
  const { done, value } = await reader.read();   // value: một đoạn byte vừa tới
  if (done) break;
  got += value.byteLength;                       // → thanh tiến độ
}
```

- Biết `Content-Length` (file thường) thì hiện phần trăm.
- Video HD ghép bằng ffmpeg (M6) không có `Content-Length`, nên hiện số MB đã tải và thanh chạy không xác định (`<progress>` không có `value`).
- Giới hạn **150 MB** cho mỗi lần lưu (cả loạt dùng chung một ngân sách), vì toàn bộ nằm trong RAM điện thoại. Vượt thì dừng và gợi ý ZIP hoặc tải về máy.

### Lỗi giữa chừng không phải lỗi của người dùng

| Mã | Xử lý |
|---|---|
| `410` link hết hạn | Lấy link mới **một lần** (`refreshLinks`: phân tích lại, thay `href` ngay trong thẻ, không vẽ lại), rồi tải tiếp **từ file đang dở** |
| `429` quá nhiều lượt tải | Chờ đúng `Retry-After` giây rồi thử lại, tối đa 3 lần |
| Người dùng đóng bảng | `AbortController` huỷ file đang tải |

Cả loạt tải **từng file một** (mỗi lúc chỉ 1 file), nên luôn dưới giới hạn `MAX_STREAMS_PER_IP = 3` của M8. Test kiểm `maxAtOnce === 1`.

### Import động: trang chủ không phải tải `save.js`

```js
saveModule ??= import(CONFIG.saveJs);   // chỉ chạy khi có người bấm nút lưu
```

`save.js` là **ES module** (`export function …`). `import()` trả một Promise, và `??=` giữ lại Promise đó, nên bấm lần hai không tải lại. Người chỉ tải một video thì không bao giờ phải tải phần code này. CSP `script-src 'self'` vẫn cho phép, vì file nằm trên chính server.

### `<dialog>`: bảng chọn có sẵn trong trình duyệt

`dialog.showModal()` cho ta miễn phí: phủ mờ phía sau (`::backdrop`), khoá focus bên trong bảng, phím Esc để đóng, và trình đọc màn hình hiểu đây là hộp thoại. Trên điện thoại, CSS đặt bảng sát đáy màn hình (bottom sheet); trên máy tính thì đặt giữa.

## Thử tay

1. Mở trang trên Chrome máy tính: có nút "Lưu vào Ảnh" không? Gõ `navigator.canShare` trong Console để xem.
2. Trong `script_json`, bỏ `.replace(…)` rồi chạy `cargo test script_json`. Đọc thông báo lỗi.
3. Đổi `MAX_BUSY_RETRIES` thành `0` rồi chạy `npx playwright test specs/save.spec.js --project=desktop`. Test nào đỏ?
4. Trong DevTools → Network, bấm "Tải tất cả" → "Tải lần lượt". Các request `/dl/` cách nhau bao lâu?

## Tự kiểm tra

- Vì sao không gọi `navigator.share()` ngay khi tải xong?
- Nếu bỏ `<` thì lỗ hổng xảy ra **khi nào**? (Gợi ý: nghĩ xem giá trị nào trong JSON có thể đến từ người dùng.)
- Vì sao "Lưu vào Ảnh" chọn bản `universal` chứ không chọn bản nét nhất?
- Tải cả loạt cùng lúc (song song) thì nhanh hơn. Vì sao ta không làm vậy?
