# M6 — `GET /dl/{token}`: tải file và ghép HD

> Code của bài này: [`src/stream/mod.rs`](../../../src/stream/mod.rs), [`src/stream/direct.rs`](../../../src/stream/direct.rs), [`src/stream/mux.rs`](../../../src/stream/mux.rs), [`src/routes/download.rs`](../../../src/routes/download.rs), [`src/cache.rs`](../../../src/cache.rs) (`ShortLinkCache`), [`tests/download_test.rs`](../../../tests/download_test.rs)

M6 là lúc server **thật sự gửi file** cho điện thoại. Nguyên tắc: file đi qua server như nước qua ống — **không chứa lại**: không đệm cả file trong RAM, không ghi đĩa.

```
Bản thường (Direct)                              Bản HD (Muxed)
phone ─► /dl/<token> ─► mở token                  phone ─► /dl/<token> ─► mở token
          │                                                 │ chờ chỗ trống ffmpeg (≤ 10s, không thì BUSY)
          ▼                                                 ▼
   CDN ──từng mẩu 64 KB──► phone                    CDN video ─┐
   (Range: tải tiếp được)                            CDN audio ─┴► ffmpeg -c copy ─► stdout ─► phone
```

Kết quả thử với CDN thật: TikTok video (có cookie) ✅, IG reel ghép 1080p VP9 + AAC ✅, ảnh + nhạc slideshow TikTok ✅, `Range: bytes=1000000-` → `206` ✅.

---

## 1. `Stream` — "iterator bất đồng bộ"

M2 có iterator (`.iter().filter()…`): lấy từng phần tử **ngay**. `Stream` cũng vậy nhưng mỗi phần tử phải **chờ** (mẩu dữ liệu tiếp theo từ mạng):

| | Lấy phần tử tiếp theo | Hết |
|---|---|---|
| `Iterator` | `iter.next()` | `None` |
| `Stream` | `stream.next().await` | `None` |

Body của response là một stream các mẩu `Bytes`:

```rust
let chunks = upstream.bytes_stream();          // stream từ CDN (reqwest)
*response.body_mut() = Body::from_stream(capped(chunks, max));
```

axum đọc từng mẩu và gửi ngay cho điện thoại. Mẩu nào là `Err` → axum **cắt kết nối** → điện thoại báo "tải lỗi". Đây là điều ta muốn khi hỏng giữa chừng: nếu stream kết thúc "êm", điện thoại sẽ lưu một video **thiếu đuôi** như thể thành công.

## 2. `unfold` — tự viết stream bằng một hàm "bước tiếp theo"

```rust
futures_util::stream::unfold(state, next_chunk)

async fn next_chunk(mut state: MuxState) -> Option<(Result<Bytes, io::Error>, MuxState)> {
    // đọc mẩu tiếp theo từ stdout của ffmpeg…
    // Some((mẩu, state))  → còn nữa, lần sau gọi tiếp với state này
    // None                → hết
}
```

Ví von: băng chuyền. `unfold` gọi `next_chunk` với "trạng thái", nhận lại **một sản phẩm + trạng thái mới**, rồi lặp lại cho tới khi nhận `None`.

Điểm hay: `MuxState` **chứa luôn** tiến trình ffmpeg (`Child`) và "vé" chỗ ffmpeg (`OwnedSemaphorePermit`). Body sống bao lâu thì chúng sống bấy lâu. Điện thoại ngắt → axum bỏ (drop) body → drop `MuxState` → drop `Child` → **ffmpeg bị kill** (`kill_on_drop`, M3) và drop vé → **trả chỗ**. Không cần dòng code dọn dẹp nào (Drop, M3). Hai test `ffmpeg_is_killed_when_the_client_leaves_*` dùng `pgrep` để chứng minh.

## 3. Vì sao body cần `'static` và `Send`

Handler `download` chạy xong và **trả về** response — nhưng body vẫn còn chạy tiếp (gửi file vài phút). Nên body:

- không được **mượn** gì của handler (handler đã kết thúc) → phải **sở hữu** mọi thứ nó dùng = `'static`;
- có thể được chạy ở luồng khác → `Send`.

Vì vậy dùng `acquire_owned()` (vé tự sở hữu, cần `Arc<Semaphore>`) thay vì `acquire()` (vé mượn từ semaphore). Và `capped` có điều kiện `S: Stream<…> + Send + 'static`.

## 4. Header HTTP trong Rust

```rust
use axum::http::{header, HeaderValue};

header::CONTENT_TYPE                                // tên header có sẵn (hằng số), khỏi gõ sai chính tả
HeaderValue::from_static("private, no-store")       // giá trị cố định: kiểm tra lúc biên dịch
HeaderValue::from_str(&content_disposition(name))   // giá trị động: trả Result (có thể sai)
```

Quy tắc an toàn trong `direct.rs`: header đi qua server theo **danh sách cho phép** cả hai chiều:

- Lên CDN: chỉ header trong token + `Range` (đã kiểm tra) + `If-Range`. Header của điện thoại (cookie của trang khác, IP…) không bao giờ lên CDN.
- Về điện thoại: chỉ `Content-Length`, `Content-Range`, `Accept-Ranges`, `ETag`, `Last-Modified` (hằng `FORWARDED`). `Set-Cookie` của CDN bị bỏ (có test).

## 5. Closure `move` — mang theo đồ vào trong

```rust
let redirect_policy = policy.clone();
.redirect(Policy::custom(move |attempt| {
    if redirect_policy.allows(attempt.url()) { attempt.follow() } else { attempt.error(...) }
}))
```

Closure này được reqwest giữ lại và gọi **sau này** (mỗi lần CDN chuyển hướng). Nó không thể mượn `policy` của hàm `new` (hàm đó kết thúc từ lâu), nên `move` = **chuyển quyền sở hữu** bản sao `redirect_policy` vào trong closure. Clone trước rồi move là mẫu rất hay gặp.

## 6. Việc chạy nền: `tokio::spawn` + `JoinHandle`

```rust
let stderr = tokio::spawn(read_tail(stderr, MAX_STDERR));   // đọc stderr của ffmpeg ở nền
// … lúc cần:
let text = stderr.await;                                    // lấy kết quả của việc nền
```

Phải có người đọc stderr liên tục, nếu không ffmpeg ghi đầy ống stderr và **đứng hình** (giống chuyện deadlock ở M3). `spawn` trả về `JoinHandle` — "phiếu hẹn" để lấy kết quả sau.

Để ý: biến `stderr` được khai báo **hai lần** (`let stderr = child.stderr.take()…;` rồi `let stderr = tokio::spawn(…);`). Đó là **shadowing**: tên cũ bị "che" bởi giá trị mới, hợp lệ trong Rust và hay dùng khi biến đổi một thứ qua nhiều bước.

## 7. `let … else` với enum

```rust
let Job::File { source, filename, .. } = state.tokens.open(&token)? else {
    return Err(/* token ZIP gửi nhầm vào /dl */);
};
```

"Nếu kết quả là `Job::File` thì lấy `source`, `filename` ra dùng; nếu là loại khác thì thoát." `..` = bỏ qua các trường còn lại (`kind`).

## 8. Danh sách CDN — hàng rào thứ hai

Token do server tạo nên vốn đã không giả được (M4). Nhưng nếu một ngày extractor trả về URL lạ, `CdnPolicy::allows` vẫn chặn: chỉ https, không cổng, domain thuộc `CDN_DOMAINS`. Bị chặn → lỗi 500 + log `error` kèm **tên host** để phát hiện nhanh (ví dụ TikTok đổi sang CDN mới). Chế độ cho test (`loopback_for_tests`) chỉ cho `127.0.0.1` và **chỉ tạo được bằng code**, không bật được qua `.env`.

## 9. Test với "CDN giả" và ffmpeg thật

- **wiremock + header matcher**: `.and(has_header("Cookie", "tt_chain_token=abc"))` — mock chỉ khớp khi server gửi đúng header → chứng minh token mang header tới CDN.
- **Server TCP tự viết** (`unknown_size_over_the_limit_breaks_the_stream`): wiremock luôn gửi `Content-Length`, nên để thử "không biết trước dung lượng" ta tự viết vài dòng server trả `Transfer-Encoding: chunked`.
- **`OnceLock`**: tạo file mp4 mẫu bằng ffmpeg **một lần** cho mọi test (`static SAMPLES: OnceLock<…>` + `get_or_init`).
- `std::process::Command` (chạy và chờ, trong test) khác `tokio::process::Command` (async, trong server).

## 10. Bài học thật: chương trình ngoài có thể "nói dối" là thành công

Khi viết test `muxed_download_cut_short_by_the_cdn_ends_with_an_error` (CDN giả gửi nửa file rồi ngắt), test **fail**: ffmpeg coi input bị cắt là hết file bình thường và thoát với mã **0** — code Rust của mình làm đúng ("mã 0 = thành công") nhưng kết quả vẫn sai. Sửa bằng cờ `-xerror` của ffmpeg. Bài học: code của mình đúng chưa đủ, phải **test cả hành vi của công cụ bên ngoài** trong tình huống hỏng.

## 11. Cache link rút gọn

`ShortLinkCache` (cache.rs): `vt.tiktok.com/ZS…` → link thật, nhớ 24 giờ (link rút gọn luôn trỏ về cùng một bài). Dán lại cùng link rút gọn không tốn request nào tới TikTok. Hàm `resolve` nhận `&impl Redirects` (M2) nên test được bằng bản giả đếm số lần gọi.

---

## Thử tay

1. **Tải thật**: `cargo run`, phân tích một reel IG bằng `curl` (M5), rồi `curl -o hd.mp4 "localhost:8080<download_url của 1080p>"` và `ffprobe hd.mp4`. Thấy `vp9` + `aac`?
2. **Tải tiếp**: với link bản `HD` (thường): `curl -r 1000000- -o part.mp4 -D - "localhost:8080<download_url>"` — xem dòng `HTTP/1.1 206` và `content-range`.
3. **Ngắt giữa chừng**: bắt đầu tải bản 1080p bằng `curl`, bấm Ctrl+C ngay, rồi `pgrep -a ffmpeg` — còn ffmpeg nào không?
4. **Kết thúc "êm" là nguy hiểm**: trong `mux.rs`, hàm `next_chunk`, tạm đổi nhánh lỗi `_ => { … Some((Err(abort(…)), state)) }` thành `_ => None`, rồi chạy `cargo test --test download_test muxed_download_cut_short`. Test fail với thông báo gì? Thử tiếp: trả lại như cũ nhưng xoá `"-xerror"` trong `command_args` — test lại fail. Vì sao cần **cả hai**? (Xong thì trả lại.)
5. **`'static`**: trong `mux.rs`, đổi `acquire_owned()` thành `acquire()` (và kiểu `_slot` thành `SemaphorePermit<'_>`). Đọc lỗi compiler về lifetime.

## Tự kiểm tra

- Vì sao server chờ byte đầu tiên của ffmpeg rồi mới gửi header `200`?
- Điện thoại ngắt kết nối khi đang tải bản HD: những gì xảy ra, theo thứ tự? Dòng code nào lo việc kill ffmpeg?
- Tải bằng nhiều mẩu `Range` nhỏ có lách được `MAX_FILESIZE_MB` không? Vì sao?
- Vì sao không chuyển tiếp `Set-Cookie` của CDN về điện thoại?
