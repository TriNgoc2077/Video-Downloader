# M18 — Trang pháp lý, danh sách gỡ, log không có IP

> Code của bài này: [`src/takedown.rs`](../../../src/takedown.rs), [`src/limits.rs`](../../../src/limits.rs) (`LogTag`), [`src/error.rs`](../../../src/error.rs) (`log_safe`, `ContentRemoved`), [`templates/legal/`](../../../templates/legal/), [`scripts/takedown-key.sh`](../../../scripts/takedown-key.sh), [`tests/takedown_test.rs`](../../../tests/takedown_test.rs), [`tests/log_privacy_test.rs`](../../../tests/log_privacy_test.rs), [`tests/legal_test.rs`](../../../tests/legal_test.rs)

Bài này giải thích:

1. Danh sách gỡ: `RwLock<Arc<HashSet<…>>>`, đọc lại file khi đổi, `spawn_blocking`.
2. Mã băm có khoá cho IP trong log.
3. Bắt log trong test (`tracing` subscriber riêng, trait `MakeWriter`).
4. Struct có lifetime trong template (`Legal<'a>`).
5. Kiến thức web: `451`, `localStorage` / service worker cache có phải "dữ liệu" không, ảnh nhúng của bên thứ ba thấy gì.

---

## 1. Danh sách gỡ

### Một tập dùng chung, thay cả khối khi đọc lại

```rust
pub struct Takedowns {
    file: Option<PathBuf>,
    state: RwLock<State>,
}
struct State {
    entries: Arc<HashSet<(Platform, String)>>,
    stamp: Option<(SystemTime, u64)>,   // ngày sửa + kích thước file
    unreadable: bool,
}
```

- **`RwLock`**: nhiều request **đọc** cùng lúc được (`read()`), chỉ lúc thay danh sách mới cần khoá **ghi** (`write()`). Khác `Mutex` (M8) ở chỗ người đọc không chặn nhau.
- `HashSet<(Platform, String)>`: tập các cặp. Để làm khoá của `HashSet`, kiểu phải có `Hash + Eq`. Lần đầu compile báo `the method contains exists … but its trait bounds were not satisfied`: `Platform` chưa có `Hash`. Sửa bằng một chữ trong `#[derive(…, Hash, …)]`.
- Đọc lại thì dựng **tập mới hoàn chỉnh** rồi mới thay vào (`state.entries = Arc::new(entries)`). Không bao giờ có lúc request thấy danh sách "đọc dở".

### Biết file đổi mà không đọc nó

`stamp_of` chỉ hỏi hệ điều hành ngày sửa và kích thước (`fs::metadata`), rẻ hơn nhiều so với đọc cả file. Mỗi 60 giây so stamp; khác thì mới đọc. File hỏng hoặc bị xoá → **giữ danh sách cũ** và chỉ `warn` **một lần** (cờ `unreadable`), không lặp lại mỗi phút.

### `spawn_blocking`

```rust
let list = Arc::clone(&list);
let _ = tokio::task::spawn_blocking(move || list.reload_if_changed()).await;
```

`std::fs` là I/O **chặn**: trong lúc chờ đĩa, luồng đứng yên. Các luồng async của tokio phục vụ mọi request, chặn một luồng là làm chậm người khác. `spawn_blocking` đẩy việc đó sang **nhóm luồng riêng cho việc chặn**. File ở đây rất nhỏ nên ảnh hưởng không đáng kể, nhưng đây là thói quen đúng.

`self: &Arc<Self>` trong `spawn_reload` là cách viết method chỉ gọi được trên `Arc<Takedowns>`: task nền cần **một bản `Arc` của riêng nó** để sống lâu hơn hàm gọi.

### Tra theo id của extractor, không theo link

`/api/resolve` kiểm **sau** khi có `MediaInfo`: `state.takedowns.contains(info.platform, &info.id)`. Một bài có nhiều cách viết link (rút gọn, có `?…`, IG shortcode); id do extractor trả về thì chỉ có một. Kiểm cả khi kết quả lấy từ cache, nên bài vừa thêm vào danh sách bị chặn ngay cả khi đang nằm trong cache 10 phút.

`scripts/takedown-key.sh <link>` hỏi server đang chạy và in đúng dòng cần thêm (`tiktok:7301…`).

## 2. Mã băm có khoá cho IP

```rust
let mut hasher = Sha256::new();
hasher.update(self.key);          // 32 byte ngẫu nhiên, tạo lúc khởi động
hasher.update(v4.octets());       // 4 byte của IP
hasher.finalize()[..6]            // 6 byte = 12 chữ số hex
```

Vì sao **có khoá**: IPv4 chỉ có ~4 tỉ địa chỉ. `sha256(IP)` trần thì ai cũng thử hết 4 tỉ giá trị trong vài phút và tìm lại được IP. Thêm khoá bí mật vào trước thì không có khoá là không thử được. Khoá không ghi ra đâu cả, đổi mỗi lần khởi động: log của hai lần chạy không ghép với nhau được.

`match ip.to_canonical() { IpAddr::V4(v4) => …, IpAddr::V6(v6) => … }`: `::ffff:1.2.3.4` và `1.2.3.4` là cùng một máy, nên chuẩn hoá trước khi băm (test `log_tags_hide_the_address`).

## 3. Bắt log trong test

```rust
#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Write for Captured { … }                         // nơi log được ghi vào
impl<'a> MakeWriter<'a> for Captured {                // tracing tạo writer mỗi dòng
    type Writer = Self;
    fn make_writer(&'a self) -> Self { self.clone() }
}

let subscriber = tracing_subscriber::fmt().with_writer(captured.clone())
    .with_max_level(tracing::Level::TRACE).finish();
let _guard = tracing::subscriber::set_default(subscriber);
```

- `type Writer = Self;` là **kiểu liên kết** (associated type) của trait: trait để chỗ trống cho kiểu, người cài đặt điền vào.
- `set_default` chỉ áp dụng cho **luồng hiện tại** và chỉ khi `_guard` còn sống. `#[tokio::test]` mặc định chạy một luồng, nên mọi log của request trong test đều vào `Captured`. Đặt tên `_guard` (không phải `_`): `let _ = …` huỷ giá trị **ngay lập tức**.
- Test đặt mức `TRACE` (thấp nhất) để bắt cả dòng `trace!`/`debug!`, rồi kiểm không có IP, link, id bài, token. Có thêm một `assert!(!log.is_empty())`: test kiểm "không chứa X" mà log rỗng thì luôn xanh, không chứng minh gì.

Test này bắt được ba chỗ trước đây có thể rò: dòng `trace` của M16 ghi IP thật, dòng `debug` của extractor ghi `%url`, và `detail` của lỗi (stderr của yt-dlp có link và id bài). `log_safe` thay link bằng `<url host>` và id sau `[TikTok]` bằng `<id>`.

## 4. `Legal<'a>`: struct mượn dữ liệu

```rust
pub struct Legal<'a> {
    pub site: &'a Site,
    pub updated: String,
}
pub struct PrivacyPage<'a> { pub layout: Layout, pub legal: Legal<'a> }
```

Trang chỉ cần **đọc** `Site` trong lúc dựng HTML, nên giữ tham chiếu `&'a Site` thay vì sao chép. `'a` nói với compiler: "`PrivacyPage` không được sống lâu hơn `Site` nó mượn". Askama sinh code cho struct có lifetime bình thường; template viết `{{ legal.site.contact_email }}` như mọi trường khác.

---

## Kiến thức web

### `451 Unavailable For Legal Reasons`
Mã HTTP riêng cho "có, nhưng bị chặn vì lý do pháp lý" (số lấy từ tiểu thuyết *Fahrenheit 451*). Khác `404` (không có) và `403` (không được phép). `app.js` hiện câu riêng và **không** có nút "Thử lại": thử lại không đổi được gì.

### Trên máy người dùng: cookie, `localStorage`, cache của service worker
Cả ba đều là dữ liệu trang web để lại trên máy, nên trang Quyền riêng tư liệt kê đủ: không cookie, `localStorage` chỉ có `pg-theme`, service worker giữ file giao diện. Test `the_privacy_page_matches_the_code` đọc chính `app.js` / `save.js` / `install.js`: thêm `localStorage` hay `document.cookie` ở đâu là test đỏ, nhắc sửa trang.

### Ảnh nhúng của bên thứ ba
Thumbnail được tải thẳng từ CDN của TikTok / Meta (không qua server, ADR-9). Trình duyệt mở kết nối tới máy chủ của họ, nên họ thấy IP và thông tin trình duyệt. `Referrer-Policy: no-referrer` chỉ giấu **trang nào** đã mở ảnh, không giấu IP. Vì vậy trang Quyền riêng tư phải nói điều này ra.

### Bảng trên điện thoại
Bảng 3 cột trên màn hình 390 px phải cuộn ngang, và cột cuối bị khuất. Dưới 640 px, CSS đổi mỗi hàng thành một **thẻ**: `display: block` cho `tr/th/td`, tên cột lấy từ thuộc tính `data-label` qua `td::before { content: attr(data-label) }`. `<thead>` được ẩn bằng cách chỉ ẩn với mắt (`clip-path`), trình đọc màn hình vẫn đọc được.

---

## Thử tay

1. Tạo `takedown.txt` có dòng `tiktok:7658861391901740308`, chạy `TAKEDOWN_FILE=takedown.txt cargo test --test takedown_test`, rồi sửa test để in `state.takedowns.len()` sau mỗi lần `reload_if_changed`.
2. Trong `limits.rs`, đổi `tags.of(ip)` thành `ip` ở dòng `trace!`. Chạy `cargo test --test log_privacy_test`: test đỏ, in ra dòng log có IP.
3. Bỏ dòng `log_safe` trong `error.rs` (`let detail = self.detail.clone();`), chạy lại: thấy link và id bài trong log.
4. Đổi `OPERATOR_NAME="Tên bạn"` trong `.env`, `cargo run`, mở `/chinh-sach-quyen-rieng-tu`.
