# M3 — Extractor: gọi yt-dlp / gallery-dl và chọn định dạng

> Code của bài này: [`src/model.rs`](../../../src/model.rs), [`src/extractor/`](../../../src/extractor/) (`mod.rs`, `process.rs`, `ytdlp.rs`, `gallerydl.rs`, `select.rs`, `fake.rs`), [`tests/select_test.rs`](../../../tests/select_test.rs), [`tests/extractor_live_test.rs`](../../../tests/extractor_live_test.rs), [`scripts/make-fixtures.py`](../../../scripts/make-fixtures.py)

M3 là "bộ máy" của dự án: nhận link đã kiểm tra (M2) → chạy yt-dlp hoặc gallery-dl → đọc JSON → chọn ra **tối đa 3 lựa chọn tải** cho mỗi video/ảnh.

```
NormalizedUrl ──► Router ──┬─► YtDlp ─────┐  (chạy chương trình ngoài: process.rs)
   (M2)          route()   └─► GalleryDl ─┘
                                 │ JSON
                                 ▼
                          select.rs (§9) ──► MediaInfo { items: [ { formats: [...] } ] }
```

Kết quả với 6 link mẫu (khớp Phase 0):

| Mẫu | Lựa chọn |
|---|---|
| TikTok video | `540p` (h264, xem mọi nơi) · `1080p` (h265) |
| IG reel | `HD` (progressive) · `1080p` (ghép hình + tiếng bằng ffmpeg, VP9) |
| FB reel | `HD` · `1440p` (ghép, AV1) · `SD` |
| IG carousel | 6 ảnh gốc |
| TikTok slideshow | 29 ảnh + 1 MP3 |
| FB bài ảnh | 1 ảnh png (yt-dlp bó tay → tự chuyển sang gallery-dl) |

---

## 1. Module dạng thư mục, `super`, `pub(crate)`

Khi một module lớn dần, tách thành thư mục:

```
src/extractor/mod.rs        ← "cửa chính" của module extractor
src/extractor/process.rs    ← khai báo trong mod.rs bằng `pub mod process;`
```

- `super::` = "module cha". Trong `ytdlp.rs`: `use super::{Extractor, Limits};` lấy từ `mod.rs`.
- `pub(crate)` = công khai **trong dự án**, nhưng không cho bên ngoài (kể cả thư mục `tests/`). Ví dụ `safe_url` trong `select.rs`: `gallerydl.rs` dùng được, người ngoài thì không — đỡ phải giữ nó ổn định như API.

## 2. `enum` mang dữ liệu — lời hứa ở M1

```rust
pub enum Source {
    Direct(Remote),                          // 1 file
    Muxed { video: Remote, audio: Remote },  // 2 file, ffmpeg ghép lúc tải
}
```

Mỗi lựa chọn mang **dữ liệu riêng**. Dùng `match` để lấy ra, compiler bắt xử lý đủ cả hai:

```rust
match &format.source {
    Source::Direct(remote) => /* tải 1 file */,
    Source::Muxed { video, audio } => /* chạy ffmpeg */,
}
```

So với cách "struct có 3 trường `url`, `video_url`, `audio_url`, cái nào không dùng thì để trống": enum **không thể** ở trạng thái vô lý (vừa Direct vừa có audio_url).

## 3. serde: đọc JSON lạ một cách an toàn

JSON của yt-dlp có hàng trăm trường, khác nhau theo nền tảng. Ta chỉ khai báo những trường cần:

```rust
#[derive(Deserialize)]
pub struct RawFormat {
    pub format_id: Option<String>,   // thiếu hoặc null → None, không lỗi
    pub vcodec: Option<String>,
    #[serde(default)]                // thiếu → giá trị mặc định (HashMap rỗng)
    pub http_headers: HashMap<String, String>,
    // ... các trường khác trong JSON bị BỎ QUA
}

#[serde(rename = "_type")]           // tên trong JSON khác tên trong Rust
pub kind: Option<String>,
```

Khi không biết trước hình dạng (gallery-dl trả `[3, "url", {...}]` — mảng trộn số, chuỗi, object), dùng **`serde_json::Value`** = "JSON bất kỳ", rồi hỏi từng phần: `parts.first().and_then(Value::as_i64)`.

`serde_json::from_slice(...)` trả `Result` → JSON hỏng thành **lỗi**, không bao giờ làm sập server (có test `broken_json_is_an_error_not_a_panic`).

## 4. Chạy chương trình ngoài (`process.rs`)

```rust
let mut child = Command::new(program)
    .args(args)                 // MẢNG tham số — không qua shell
    .stdin(Stdio::null())
    .stdout(Stdio::piped())     // "nối ống" để đọc output
    .stderr(Stdio::piped())
    .kill_on_drop(true)         // bỏ `child` đi là tiến trình bị kill
    .spawn()?;
```

**Vì sao không qua shell?** Nếu viết `sh -c "yt-dlp {url}"`, một URL chứa `$(rm -rf ~)` sẽ bị shell **chạy**. Với mảng tham số, nó chỉ là chữ. Test `arguments_are_not_interpreted_by_a_shell` chứng minh điều đó.

Ba "hàng rào" bảo vệ server:

| Hàng rào | Code | Ví von |
|---|---|---|
| Tối đa N tiến trình cùng lúc | `Semaphore` | Bãi xe có N chỗ: hết chỗ thì xếp hàng |
| Quá giờ thì kill | `tokio::time::timeout` + `kill_on_drop` | Đồng hồ bấm giờ |
| Output tối đa 20 MB | `reader.take(limit + 1)` | Cái xô có vạch: tràn là dừng |

## 5. Drop — "ra khỏi phạm vi là tự dọn"

Rust không có garbage collector. Khi một giá trị **ra khỏi phạm vi** (hết khối `{ }`), Rust tự gọi phần "dọn dẹp" của nó (trait `Drop`). Dự án dùng điều này hai lần:

```rust
let _slot = self.slots.acquire().await?;   // lấy 1 chỗ trong bãi xe
// ... chạy yt-dlp ...
// hết hàm → `_slot` bị drop → tự trả chỗ. Không cần nhớ "release()".
```

```rust
tokio::time::timeout(self.timeout, self.run_inner(...)).await
```

Hết giờ → `timeout` **bỏ** (drop) việc đang chạy dở → `child` bên trong bị drop → `kill_on_drop` giết tiến trình. Không cần code dọn dẹp riêng cho trường hợp lỗi. Test `slow_process_times_out_and_is_killed` dùng `pgrep` để chắc chắn tiến trình đã chết thật.

## 6. Chạy hai việc song song: `try_join!`

```rust
let (stdout, stderr) = tokio::try_join!(
    read_capped(stdout, self.max_stdout),
    read_tail(stderr, MAX_STDERR)
)?;
```

Phải đọc **cùng lúc** cả hai ống. Nếu đọc stdout xong mới đọc stderr: chương trình ghi nhiều vào stderr → ống đầy → nó **đứng chờ** ta đọc → ta lại đang chờ stdout kết thúc → kẹt mãi (deadlock). `try_join!` = chờ cả hai, nhưng **dừng ngay** nếu một bên lỗi.

## 7. Struct generic + điều kiện trên `impl`

```rust
pub struct Router<Y, G> { ytdlp: Y, gallerydl: G }

impl<Y, G> Extractor for Router<Y, G>
where
    Y: Extractor + Sync,
    G: Extractor + Sync,
{ ... }
```

Đọc là: "`Router` với **bất kỳ** hai kiểu `Y`, `G` nào cũng là một `Extractor`, **miễn là** `Y`, `G` cũng là `Extractor`". Chạy thật: `Router<YtDlp, GalleryDl>`. Test: `Router<FakeExtractor, FakeExtractor>` — cùng logic chọn công cụ + fallback, không cần cài yt-dlp.

`Sync` = "nhiều luồng cùng **đọc** được an toàn". Cần vì server xử lý nhiều request song song trên nhiều luồng. Hầu hết kiểu tự động là `Sync`; compiler sẽ báo nếu thiếu.

## 8. Đổi lỗi qua nhiều tầng bằng `From`

Mỗi tầng có kiểu lỗi riêng, chi tiết vừa đủ cho tầng đó:

```
ProcessError (process.rs)  ──From──►  ExtractError (extractor)  ──From──►  AppError (HTTP, M1)
  Timeout, OutputTooLarge…             Unsupported, NoMedia,                 mã lỗi §14 + status
                                       LoginRequired… (để Router                  │
                                       biết có nên thử gallery-dl)                ▼
                                                                         JSON cho người dùng
```

Nhờ các `impl From<...>`, chỉ cần `?`:

```rust
let output = self.runner.run(...).await?;   // ProcessError tự thành ExtractError
```

`ExtractError` chi tiết hơn `AppError` vì Router cần phân biệt "công cụ này không hợp" (thử công cụ khác) với "bài riêng tư" (dừng luôn).

## 9. Lifetime đầu tiên: `Candidate<'a>`

```rust
struct Candidate<'a> {
    raw: &'a RawFormat,   // MƯỢN một format trong danh sách gốc
    resolution: Option<u32>,
    // ...
}
```

`'a` (đọc là "lifetime a") là **nhãn thời hạn mượn**: "`Candidate` không được sống lâu hơn cái `RawFormat` nó mượn". Compiler dùng nhãn này để chặn lỗi kinh điển "dùng dữ liệu đã bị xoá". Ở đây mượn thay vì sao chép vì yt-dlp trả ~15 format, mỗi cái có URL dài — chỉ cần đọc để so sánh.

Đa số trường hợp compiler **tự suy ra** lifetime; chỉ phải viết khi struct giữ tham chiếu, như ở đây.

## 10. Sắp xếp theo nhiều tiêu chí

```rust
fn better(a: &Candidate, b: &Candidate) -> Ordering {
    let key = |c: &Candidate| (c.resolution.unwrap_or(0), c.format_id() == "hd");
    key(b).cmp(&key(a))                          // độ phân giải lớn hơn, rồi "hd" hơn "sd"
        .then(b.tbr().total_cmp(&a.tbr()))       // rồi bitrate cao hơn
        .then(b.filesize.cmp(&a.filesize))
}
list.sort_by(|a, b| better(a, b));
```

- Tuple so sánh **từng phần tử từ trái sang phải** → gom nhiều tiêu chí rất gọn.
- `b.cmp(a)` (đảo thứ tự) = sắp **giảm dần**. Hoặc dùng `Reverse`: `sort_by_key(|f| Reverse(f.resolution))`.
- `f64` không có `cmp` thường (vì `NaN`), nên dùng `total_cmp`.

Các công cụ iterator mới gặp: `partition` (chia đôi theo điều kiện), `filter_map` (lọc + biến đổi một lượt), `zip` (ghép cặp hai `Option`/danh sách).

## 11. Cú pháp nhỏ mà tiện

```rust
// "if let" nối điều kiện bằng && (Rust 2024)
if let Some(best) = modern.first()
    && best.resolution.unwrap_or(0) > default_resolution
{ ... }

// "let ... else": không khớp thì thoát sớm
let Some(parts) = message.as_array() else { continue };

// Tạo struct từ mặc định, chỉ đổi vài trường
let limits = Limits { max_filesize_bytes: 1_000_000, ..Limits::default() };
```

## 12. `AtomicUsize` — bộ đếm an toàn nhiều luồng

`FakeExtractor` đếm số lần bị gọi (để test "cache hit không gọi extractor lần 2" ở M5). Với một con số đơn giản, `AtomicUsize` gọn hơn `Mutex` (M2): `fetch_add(1, …)` tăng an toàn mà không cần khoá.

## 13. Fixture: dữ liệu thật, đã làm sạch

`tests/fixtures/*.json` là output thật của Phase 0, nhưng đã chạy qua `scripts/make-fixtures.py`: URL CDN có chữ ký → URL giả (giữ host + đuôi file), cookie thật → `fake-…` (giữ dấu ngoặc kép để test việc bỏ ngoặc), tên/tiêu đề → chữ mẫu. **Không bao giờ commit token/cookie thật**, kể cả khi đã hết hạn.

Hai loại test bổ sung nhau:

| | Chạy | Cần mạng | Phát hiện |
|---|---|---|---|
| `select_test.rs` (fixture) | `cargo test` | Không | Logic chọn định dạng sai |
| `extractor_live_test.rs` | `cargo test --test extractor_live_test -- --ignored --test-threads 1` | Có | Nền tảng đổi API, tham số dòng lệnh sai |

---

## Thử tay

1. **Xem kết quả thật**: chạy test live ở trên (~16 giây). Thêm `println!("{info:#?}");` vào hàm `extract` trong `tests/extractor_live_test.rs`, chạy lại với `-- --ignored --nocapture tiktok_video` để xem toàn bộ `MediaInfo`.
2. **Đổi luật chọn**: trong `select.rs`, đổi `ASSUMED_PROGRESSIVE_RESOLUTION` từ `720` thành `1080`. Chạy `cargo test --test select_test`. Test nào fail, vì sao bản ghép 1080p của IG biến mất? (Xong thì trả lại.)
3. **Cảm nhận `match` enum**: thêm `Hls(Remote),` vào `enum Source` trong `model.rs`, chạy `cargo build`, xem compiler chỉ ra chỗ nào chưa xử lý. (Xong thì xoá.)
4. **Bẫy số trần**: trong bảng `ERROR_PATTERNS` (`extractor/mod.rs`), đổi `"error 403"` thành `"403"`. Chạy `cargo test --lib extractor`. Vì sao câu "`7658861391901740308: Requested post not available`" bị phân loại sai?
5. **Lifetime**: trong `select.rs`, thử xoá `<'a>` ở `struct Candidate<'a>` và `&'a` ở trường `raw`. Đọc lỗi compiler.

## Tự kiểm tra

- Vì sao `ProcessRunner` truyền tham số dạng mảng mà không ghép thành một câu lệnh?
- Điều gì xảy ra với tiến trình yt-dlp khi hết thời gian chờ? Dòng code nào lo việc đó?
- Vì sao `formats[0]` luôn là bản h264 (hoặc ảnh) chứ không phải bản chất lượng cao nhất?
- `ExtractError` và `AppError` khác nhau ở đâu? Vì sao cần cả hai?
