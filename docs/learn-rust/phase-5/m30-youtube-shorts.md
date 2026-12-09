# M30 — YouTube Shorts

File liên quan: [`src/platform.rs`](../../../src/platform.rs) (nhận link), [`src/extractor/select.rs`](../../../src/extractor/select.rs) (chọn định dạng), [`src/stream/chunked.rs`](../../../src/stream/chunked.rs) (tải theo khúc), [`src/stream/mux.rs`](../../../src/stream/mux.rs) (ghép bằng ffmpeg), [`Dockerfile`](../../../Dockerfile) (Deno). Kế hoạch và số đo: [phase-5-plan.md §3](../../phases/phase-5-plan.md).

## 1. Thử trước khi code (vẫn là bài học từ Phase 0)

Trước khi sửa dòng nào, mình chạy yt-dlp với 2 link của bạn rồi đọc kỹ JSON nó trả về. Nhờ đó biết được 4 điều, và điều nào cũng làm thay đổi thiết kế:

| Phát hiện | Hệ quả |
|---|---|
| Không có file nào sẵn cả hình và tiếng (khi chưa có Deno) | Lần tải nào cũng phải ghép bằng ffmpeg |
| Có 5 bản tiếng, trong đó 2 bản tiếng Anh do YouTube **tự lồng bằng AI** | Phải chọn đúng tiếng gốc |
| Cảnh báo "No supported JavaScript runtime" | Image phải có Deno |
| Link `googlevideo.com` có `ip=…` | Link chỉ dùng được từ máy đã phân tích. Không sao, vì server vừa phân tích vừa tải |

Sau đó, thử **trong container** (giống Render) lại lộ ra 2 điều mà máy nhà không thấy:
- Có Deno thì YouTube trả thêm file 360p sẵn cả hình và tiếng. Code cũ coi file đó là lựa chọn mặc định.
- 3 trong 4 lượt tải bị cắt giữa chừng.

Bài học: **thử trong môi trường giống production nhất có thể**, chứ không chỉ chạy `cargo test` ở máy.

## 2. Chuẩn hoá link: nhiều cách viết, một khoá

Cùng một video có thể đến dưới nhiều dạng:

```
https://youtube.com/shorts/iUhKSn4tEgk?si=XYZ        ← app YouTube chia sẻ Shorts
https://youtu.be/iUhKSn4tEgk?si=abc&t=3              ← chia sẻ video thường
https://m.youtube.com/watch?v=iUhKSn4tEgk&list=PL1   ← trình duyệt điện thoại, trong playlist
```

Tất cả đều được đưa về **một** dạng là `https://www.youtube.com/watch?v=iUhKSn4tEgk`. Lý do: URL đã chuẩn hoá là **khoá cache** (M5). Ba dạng cùng một khoá thì chỉ chạy yt-dlp một lần.

Với YouTube, mình **dựng lại URL từ mã video** chứ không sửa URL cũ (bỏ tham số, đổi host như với TikTok):

```rust
let id = youtube_video_id(&url, &host)
    .ok_or_else(|| unsupported(format!("no YouTube video id in {url}")))?;
let url = Url::parse(&format!("https://www.youtube.com/watch?v={id}"))…;
```

Cách này an toàn hơn: không tham số lạ nào lọt qua được, kể cả `&list=` (playlist) hay `&t=`.

`youtube_video_id` dùng `match` trên slice (M2):

```rust
let id = match segments.as_slice() {
    [id, ..] if host == "youtu.be" => id.to_string(),
    ["shorts" | "embed" | "live", id, ..] => id.to_string(),
    ["watch"] => url.query_pairs().find(|(name, _)| name == "v").map(|(_, v)| v.into_owned())?,
    _ => return None,   // kênh @…, playlist, tìm kiếm…
};
```

- `"shorts" | "embed" | "live"`: một nhánh khớp nhiều chuỗi.
- `[id, ..]`: lấy phần tử đầu và bỏ qua phần còn lại.
- `?` ngay trong một nhánh của `match`: không có `v=` thì cả hàm trả về `None`.
- Kiểm thêm: mã video phải đủ **11 ký tự** `A–Z a–z 0–9 - _`. Thứ như `iUhKSn4tEgk%2F..%2Fx` bị chặn ngay ở bước này.

## 3. Chọn định dạng: 3 quy tắc mới

Trong `select.rs`:

1. **Cùng độ phân giải thì ưu tiên H.264.** YouTube có mỗi cỡ ở 3 codec: H.264, VP9 và AV1. H.264 mở được ở mọi nơi, kể cả app Ảnh của iPhone. Hàm sắp xếp nhận một **tuple làm khoá**:
   ```rust
   let key = |c: &Candidate| (c.resolution.unwrap_or(0), c.codec == Codec::H264);
   key(b).cmp(&key(a))   // b trước a = sắp giảm dần
   ```
   Tuple so sánh từng phần tử từ trái sang phải. `bool` cũng so sánh được (`false < true`), nên `true` (là H.264) đứng trước.
2. **Chọn tiếng gốc**, dựa vào `language_preference` (10 là gốc, −1 là bản lồng tiếng), rồi đến bản *không* phải DRC, rồi bitrate. Mình thêm trường `language_preference: Option<i64>` vào `RawFormat`. Mọi trường đều để `Option`, nên JSON của TikTok (không có trường này) vẫn đọc được.
3. **Bỏ file 360p sẵn cả hình và tiếng của YouTube**, và khi không có file nào như vậy thì đưa **2 cỡ ghép** (1080p, 720p) thay vì 1.

**Giới hạn 3 phút** chỉ áp cho YouTube, bằng một bản sao của `Limits`:

```rust
fn limits_for(platform: Platform, limits: &Limits) -> Limits {
    let mut limits = *limits;          // Limits là `Copy`: `*` chép cả struct
    if platform == Platform::YouTube {
        limits.max_duration_secs = limits.max_duration_secs.min(YOUTUBE_MAX_DURATION_SECS);
    }
    limits
}
```

`.min()` giữ con số nhỏ hơn. Nếu bạn đặt `MAX_DURATION_SECS=60` thì YouTube cũng chỉ còn 60 giây.

**Lỗi mới `TOO_LONG`** (HTTP 422). Trước đây video quá dài trả `TOO_LARGE` ("File quá lớn"), dễ gây hiểu nhầm. Thêm một biến thể vào enum xong là compiler chỉ ra **mọi `match` chưa xử lý nó**. Đó là lợi ích của `match` không có nhánh `_`.

**Fixture từ dữ liệu thật.** `scripts/make-fixtures.py` lấy JSON thật của yt-dlp, thay URL CDN và tên người bằng giá trị giả, rồi ghi vào `tests/fixtures/yt_short.ytdlp.json`. Test chọn định dạng chạy trên dữ liệu YouTube thật mà không cần mạng.

## 4. Vì sao phải tải theo khúc (phần quan trọng nhất)

**Hiện tượng:** ffmpeg lấy cả file 1080p bằng **một** request. YouTube gửi chậm (~450–520 KB/s), rồi đóng kết nối ("Connection reset by peer").

**Thí nghiệm** (luôn đo trước khi sửa):

```
1 request cả file, -reconnect:    35 MB trong 68 s
4 request Range 10 MB (curl):     33 MB trong 1,2 s
```

Đây là cơ chế chống tải hàng loạt của YouTube: request "xin cả file" bị coi là đáng ngờ, còn request từng khúc giống trình phát video bình thường. yt-dlp cũng làm vậy (`http_chunk_size: 10485760` trong JSON).

**HTTP Range** (Kiến thức web): client gửi `Range: bytes=0-10485759` thì server trả **`206 Partial Content`** kèm `Content-Range: bytes 0-10485759/35045940`. Số sau dấu `/` là tổng dung lượng. Nút "tua" trong trình phát video, hay chức năng tải tiếp khi rớt mạng, đều dùng Range.

**Vấn đề:** ffmpeg không biết tải theo khúc. Không có tuỳ chọn nào cho việc này, ở cả bản 5.1 trong image lẫn bản 8.0 ở máy.

**Cách giải:** server tự tải hình theo khúc rồi **đẩy vào stdin của ffmpeg**. ffmpeg đọc nó như một input bình thường (`-i pipe:0`). Tiếng thì nhỏ (dưới 3 MB cho 3 phút), nên ffmpeg vẫn tự tải được.

```
googlevideo ─(Range 10 MB × n)─► task Rust ─► stdin ffmpeg (pipe:0) ─┐
googlevideo ─(audio, 1 request)──────────────────────► ffmpeg ───────┴► stdout ─► điện thoại
```

Mình thử ý tưởng bằng shell trước (`curl … | ffmpeg -i pipe:0 …`): 35 MB ghép xong trong 1 giây. Sau đó mới viết bằng Rust.

## 5. Phần Rust trong `chunked.rs` và `mux.rs`

**Vòng lặp tải theo khúc** (`copy_in_chunks`):

```rust
loop {
    let range = format!("bytes={copied}-{}", copied + chunk - 1);
    let response = cdn_get(&http, &remote).header(RANGE, range).send().await…;
    let whole_file = match response.status() {
        StatusCode::PARTIAL_CONTENT => false,
        StatusCode::OK if copied == 0 => true,                // CDN bỏ qua Range: lấy cả file
        StatusCode::RANGE_NOT_SATISFIABLE if copied > 0 => break, // vừa đúng hết file
        other => return Err(FeedError::Upstream(status_error(other))),
    };
    // … đọc body từng mảnh, ghi vào stdin của ffmpeg …
    if whole_file || got < chunk || total.is_some_and(|t| copied >= t) { break; }
}
sink.shutdown().await…;   // đóng stdin = "hết file" với ffmpeg
```

- `match` có **guard** (`if copied == 0`): cùng mã `200`, nhưng chỉ hợp lệ ở khúc đầu tiên.
- `impl AsyncWrite + Unpin` ở tham số: hàm không cần biết mình ghi vào đâu. Ở production đó là `ChildStdin` của ffmpeg; muốn test riêng thì đưa vào một `Vec<u8>`. Đây là generic qua trait (M1), phiên bản async.
- `Option::is_some_and(|t| …)`: "có giá trị **và** giá trị thoả điều kiện", gọn hơn `match`.

**Enum lỗi có ý nghĩa** (`FeedError`):

```rust
pub enum FeedError {
    Upstream(AppError), // YouTube từ chối hoặc lỗi → đây là lý do báo cho người dùng
    SinkClosed,         // ffmpeg dừng trước → lỗi của ffmpeg mới là lý do thật
}
```

Khi cả hai cùng hỏng thì phải biết **cái nào hỏng trước**. Nếu chỉ trả `String`, code gọi không phân biệt được.

**Task nền tự huỷ khi bị drop** (`Feeder`, mẫu RAII ở M8):

```rust
struct Feeder(Option<JoinHandle<Result<u64, FeedError>>>);

impl Drop for Feeder {
    fn drop(&mut self) {
        if let Some(task) = &self.0 { task.abort(); }
    }
}
```

- `tokio::spawn` trả về `JoinHandle`. **Drop `JoinHandle` không dừng task**: task vẫn chạy ngầm. Nếu người dùng đóng tab giữa chừng mà không có `Drop` này, server vẫn tiếp tục tải YouTube cho… không ai cả.
- `Feeder` nằm trong `MuxState`, mà `MuxState` sống trong body của response (M6). Client đi → body bị drop → `Feeder` bị drop → task bị `abort()`. Cùng cơ chế đó, ffmpeg bị kill (`kill_on_drop`).
- `Option<JoinHandle>` + `.take()` (M7): `result(mut self)` lấy handle ra để `await`, nên `Drop` chạy sau đó thấy `None` và không abort một task đã xong.

**Khi nào được coi là tải xong?** Trường hợp nguy hiểm nhất: khúc thứ 2 bị YouTube từ chối, task đóng stdin, ffmpeg tưởng **hết file** và **thoát thành công** với nửa video. Vì vậy ở cuối stream:

```rust
let fed = match state.feeder.take() { Some(f) => f.result().await, None => Ok(0) };
let ffmpeg_ok = matches!(state.child.wait().await, Ok(status) if status.success());
if ffmpeg_ok && fed.is_ok() { return None; }   // kết thúc sạch
// còn lại: cắt kết nối → điện thoại báo "tải thất bại" chứ không giữ nửa video
```

Hai test dựng tình huống này bằng một CDN giả trả `403` ở khúc thứ 2:
- `chunked_mux_with_a_refused_chunk_ends_with_an_error`: cắt **giữa** một mảnh mp4. ffmpeg tự thấy file hỏng và báo lỗi.
- `chunked_mux_cut_on_a_fragment_boundary_ends_with_an_error`: cắt **đúng ranh giới** mảnh (trước hộp `moof` thứ 2). ffmpeg thấy input "hết sạch sẽ" và **thoát thành công** với nửa video. Chỉ có kiểm tra `fed.is_ok()` cứu được trường hợp này. Mình đã thử bỏ kiểm tra đó: test thứ nhất vẫn xanh, test thứ hai đỏ. Bài học: **một test chỉ có giá trị khi nó đỏ được lúc code sai**.

**CDN giả hiểu Range trong test.** wiremock cho tự viết cách trả lời bằng trait `Respond`:

```rust
impl wiremock::Respond for RangeCdn {
    fn respond(&self, request: &wiremock::Request) -> ResponseTemplate { … 206 + Content-Range … }
}
```

`RangeCdn` ghi lại mọi `Range` nó nhận được (`Arc<Mutex<Vec<String>>>`, đã gặp ở M2), nên test kiểm được: đúng 3 request, đúng 3 khoảng byte.

## 6. Deno trong image (Kiến thức vận hành)

```dockerfile
COPY --from=denoland/deno:bin-2.9.8 /deno /usr/local/bin/deno
```

- `COPY --from=<image>` chép một file **từ một image khác** mà không phải chạy image đó. Đây là cách gọn nhất để lấy một binary có sẵn, không cần `curl | sh`.
- Ghim phiên bản `bin-2.9.8`, cùng lý do ghim yt-dlp (M29). Dependabot chưa theo dõi dòng này nên phải nâng tay.
- `DENO_DIR=/tmp/deno`: user `pastego` không có thư mục home, nên chỉ cho Deno chỗ ghi cache.
- `tools-check` (M29) giờ chạy thêm `deno --version`.

## 7. Kiểm trong điều kiện giống Render

```bash
docker run --memory 512m --cpus 0.5 …   # giới hạn bằng gói free của Render
```

Kết quả: 1080p 35 MB trong 4,7 s, RAM ~96 MB. Chưa trả lời được câu "IP Render có bị YouTube chặn không?". Câu đó chỉ biết khi deploy.

## Thử tay

1. `cargo test --test platform_test` rồi `cargo test --lib platform`. Thêm một dòng vào bảng `normalize_table` với link `https://www.youtube.com/shorts/iUhKSn4tEgk?feature=share` và đoán kết quả trước khi chạy.
2. Trong `select.rs`, đổi `YOUTUBE_MAX_DURATION_SECS` thành `60` rồi chạy `cargo test --test select_test`. Test nào đỏ, và vì sao lỗi là `TooLong` chứ không phải `TooLarge`?
3. Trong `mux.rs`, đổi `if ffmpeg_ok && fed.is_ok()` thành `if ffmpeg_ok` rồi chạy `cargo test --test download_test chunked`. Test nào đỏ, test nào vẫn xanh, và vì sao (xem §5)? Nhớ sửa lại.
4. Thí nghiệm bằng shell (cần chạy `docker build` trước): lấy URL format 137 bằng `docker run --rm --entrypoint /opt/tools/bin/yt-dlp pastego -g -f 137 <link>`, rồi so `curl -o /dev/null -w '%{time_total}'` cả file với `curl -r 0-10485759`.
