# M14 — PWA: manifest, icon, service worker, Share Target

> Code của bài này: [`src/routes/pwa.rs`](../../../src/routes/pwa.rs), [`src/routes/pages.rs`](../../../src/routes/pages.rs) (`share`, `offline`), [`static/sw.js`](../../../static/sw.js), [`static/icons/`](../../../static/icons/), [`scripts/make-icons.sh`](../../../scripts/make-icons.sh), [`templates/offline.html`](../../../templates/offline.html), [`tests/pages_test.rs`](../../../tests/pages_test.rs), [`tests/ui/specs/pwa.spec.js`](../../../tests/ui/specs/pwa.spec.js)

Sau M14, PasteGo **cài được lên màn hình chính** như một app. Trên Android, nó còn hiện trong menu **Chia sẻ** của TikTok/Instagram/Facebook. Bài này giải thích:

1. Phần Rust: dựng JSON và JavaScript lúc khởi động bằng `LazyLock` + `json!`, đọc query thô bằng `RawQuery` + `form_urlencoded`, `Option` trong template askama (`if let`).
2. Phần web: manifest, vòng đời service worker, Share Target, vì sao service worker **không** được đụng vào `/dl`.

---

## 1. Tạo file lúc khởi động: manifest và `sw.js`

Hai file này phải nằm ở **đường dẫn cố định** (`/manifest.webmanifest`, `/sw.js`), vì trình duyệt tìm chúng ở đó. Nội dung lại phụ thuộc vào tên file có hash: icon, `app.js`. Vì vậy server **tạo chúng một lần** lúc chạy:

```rust
static SERVICE_WORKER: LazyLock<String> = LazyLock::new(|| {
    let precache: Vec<&str> = PRECACHE.iter().map(|name| assets::url(name)).collect();
    SW_TEMPLATE
        .replace("'__VERSION__'", &format!("'{}'", version()))
        .replace("__PRECACHE__", &json!(precache).to_string())
});
```

- `SW_TEMPLATE` là `static/sw.js` (đọc bằng `include_str!`), có hai chỗ trống. `json!(precache)` biến `Vec<&str>` thành mảng JSON `["/static/app.….js", …]`, cũng là cú pháp JavaScript hợp lệ.
- `version()` băm (hash) CSS và **tên mọi file tĩnh**. Đổi bất kỳ file nào thì version đổi, nên `sw.js` khác đi từng byte, và trình duyệt cài worker mới (mục "Vòng đời").
- `.map(|name| assets::url(name))`: closure nhận `&&str` (phần tử của slice `&[&str]`). Rust tự "mở" bớt một lớp `&` khi gọi hàm nhận `&str` (auto-deref).

## 2. `RawQuery` + `form_urlencoded`: đọc query không sợ lỗi

```rust
pub async fn share(RawQuery(query): RawQuery) -> Response {
    for (key, value) in url::form_urlencoded::parse(query.unwrap_or_default().as_bytes()) { … }
```

- Extractor `Query<T>` của axum từ chối (`400`, chữ thô) khi query sai định dạng. Với `/share`, dữ liệu do **app khác** gửi tới, và ta muốn luôn hiện trang. `RawQuery` cho chuỗi query nguyên bản (`Option<String>`). `form_urlencoded::parse` thì đọc **dễ dãi**: `%ZZ` hỏng không làm nó dừng.
- `value` là `Cow<str>`: chưa cần giải mã thì **mượn**, cần thì **sở hữu**. `.into_owned()` luôn cho ra `String`.
- `fields.into_iter().flatten()`: mảng `[Option<String>; 3]` thành iterator, `flatten` bỏ các `None`. Sau đó `.join("\n")` ghép `url`, `text`, `title`, rồi `extract_url` (M11) tìm link trong đó.

## 3. `Option` trong template

```jinja
{%- if let Some(notice) = notice -%}
<div class="alert" role="alert"><p class="alert-title">{{ notice }}</p>…</div>
{%- endif -%}
```

askama hiểu `if let` giống Rust. Dấu `-` trong `{%-` / `-%}` xoá khoảng trắng hai bên thẻ. Nhờ vậy khi không có thông báo, `<div id="status">` **rỗng thật sự**, và CSS `.status:empty { display: none }` hoạt động (test `home_page_is_not_noindex` kiểm điều này).

---

## Kiến thức web

### Manifest

`/manifest.webmanifest` (JSON, `Content-Type: application/manifest+json`) cho trình duyệt biết: tên app, icon, màu, trang mở đầu (`start_url`), cách hiển thị (`display: standalone`, không có thanh địa chỉ). Có manifest hợp lệ + service worker + HTTPS thì Chrome Android cho **"Cài đặt ứng dụng"**.

Icon:
- `any` (192, 512): logo nền trong suốt.
- `maskable` (512): nền gradient **tràn viền**, logo nằm trong vùng an toàn (hình tròn 80% chiều rộng), vì Android tự cắt icon theo hình của máy (tròn, vuông bo góc…).
- `apple-touch-icon` (180): iOS không dùng icon trong manifest mà đọc thẻ `<link rel="apple-touch-icon">`. iOS hiện phần trong suốt thành màu đen, nên dùng bản tràn viền đã phủ nền.

`scripts/make-icons.sh` vẽ SVG bằng **Chrome headless** rồi thu nhỏ bằng ImageMagick. Bộ vẽ SVG riêng của ImageMagick bỏ mất gradient và nét vẽ (thử lần đầu ra icon đen). Ảnh PNG được commit, nên build server không cần hai công cụ này.

### Service worker: vòng đời

Service worker là một đoạn JS chạy **riêng**, đứng giữa trang và mạng: mọi request của trang trong phạm vi `/` đều đi qua sự kiện `fetch` của nó.

| Giai đoạn | PasteGo làm gì |
|---|---|
| `install` (lần đầu, hoặc khi `sw.js` đổi) | Cache `/offline`, `app.js`, logo. `skipWaiting()`: không đợi các tab cũ đóng |
| `activate` | Xoá cache của version cũ (`pastego-<version cũ>`), `clients.claim()`: điều khiển luôn các tab đang mở |
| `fetch` | `/static/*` → cache trước (tên có hash nên không bao giờ cũ). Mở trang → **mạng trước**, mất mạng thì trả `/offline`. `/api/`, `/dl/`, `/zip/`, `/share` → **không gọi `respondWith`**, trình duyệt tự đi mạng như không có worker |

Vì sao bỏ qua hẳn `/dl` và `/zip`: một video 200 MB đi qua `respondWith` sẽ phải chạy qua JS của worker. Việc đó dễ làm hỏng `Range` (M6), tốn RAM, và trên một số trình duyệt còn bị ngắt khi worker "ngủ". `/api/` không bao giờ được cache, vì kết quả có link tải có hạn dùng.

`sw.js` có `Cache-Control: no-cache` và tên **không** hash. Trình duyệt kiểm `sw.js` mỗi lần vào trang; chỉ cần khác một byte là cài bản mới.

### Share Target

```json
"share_target": { "action": "/share", "method": "GET", "params": { "title": "title", "text": "text", "url": "url" } }
```

Sau khi **cài** PWA trên Android, PasteGo hiện trong menu Chia sẻ. Bấm vào thì Android mở `/share?title=…&text=…&url=…`. Mỗi app để link ở một chỗ khác nhau: TikTok để trong `text`, kèm lời giới thiệu. Server tìm link (`extract_url`), điền sẵn vào ô và gắn `data-autostart`. JS xoá query khỏi thanh địa chỉ (`history.replaceState`), vì trong đó có tin nhắn của người dùng, rồi phân tích như khi dán. `/share` **không** tự gọi extractor, nên rate limit vẫn chỉ ở một chỗ (`/api/resolve`). iOS không có Share Target: người dùng iPhone dùng nút Dán.

## Thử tay

1. `cargo run`, mở Chrome → DevTools → **Application** → Manifest: có cảnh báo nào không? Mục Service workers: trạng thái là gì?
2. Vẫn trong DevTools, tab Network chọn "Offline", rồi mở `localhost:8080/abc`. Trang nào hiện ra? Thử mở `localhost:8080/api/resolve` lúc offline.
3. Sửa một chữ trong `static/app.css`, chạy lại server, tải lại trang. Trong Application → Service workers, version mới có thay bản cũ không? Cache cũ (Cache Storage) còn không?
4. Mở `localhost:8080/share?text=xem%20https://www.tiktok.com/@a/video/1` và xem điều gì xảy ra với thanh địa chỉ.

## Tự kiểm tra

- Vì sao manifest và `sw.js` **không** có tên hash, còn `app.js` thì có?
- Nếu worker cache luôn trang `/` (cache trước), người dùng sẽ gặp vấn đề gì sau khi ta deploy bản mới?
- Vì sao `/share` không phân tích link ngay trên server cho nhanh?
- `RawQuery` khác `Query<T>` ở điểm nào, và vì sao ở đây chọn `RawQuery`?
