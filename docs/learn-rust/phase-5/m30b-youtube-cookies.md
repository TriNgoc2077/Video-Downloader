# M30b — Cookies YouTube (D33)

File liên quan: [`src/extractor/ytdlp.rs`](../../../src/extractor/ytdlp.rs) (`CookieCopy`, `--cookies`), [`src/extractor/mod.rs`](../../../src/extractor/mod.rs) (phân loại lỗi), [`src/config.rs`](../../../src/config.rs) (`YOUTUBE_COOKIES_FILE`). Sổ tay: [deploy-render.md §6](../../ops/deploy-render.md).

## 1. Đọc log trước khi đoán

Trang chỉ báo "Có lỗi xảy ra". Đó là chủ ý: `detail` (stderr của yt-dlp) **chỉ ghi vào log**, không gửi cho người dùng (`src/error.rs`). Vì vậy bước đầu tiên luôn là đọc log Render, tìm `request failed`. Dòng đó nói thẳng: *Sign in to confirm you're not a bot*.

Bài học thứ hai: lỗi rơi vào `Other` → `INTERNAL` nghĩa là **bảng mẫu lỗi chưa biết câu này**. Sửa bằng cách thêm mẫu và thêm đúng câu lỗi thật vào test `error_messages_from_real_runs`. Lưu ý câu thật dùng dấu nháy cong `’` (`you’re`), nên mẫu chọn phần không có dấu nháy: `"sign in to confirm"`, `"not a bot"`.

## 2. RAII: dọn dẹp bằng `Drop`

Cần một file tạm sống đúng bằng thời gian yt-dlp chạy, rồi biến mất, **kể cả khi có lỗi giữa chừng**. Trong JS bạn sẽ viết `try { … } finally { fs.unlink(path) }`. Rust làm gọn hơn:

```rust
pub struct CookieCopy { path: PathBuf }

impl Drop for CookieCopy {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}
```

`drop` tự chạy khi biến ra khỏi phạm vi, kể cả khi hàm thoát sớm bằng `?`. Không thể quên dọn. Đây gọi là **RAII**: tài nguyên gắn với vòng đời của một giá trị (giống `MutexGuard`, `File`, `Child`).

Trong `extract`, mình gọi `drop(cookies)` ngay sau khi yt-dlp xong để xoá file sớm, thay vì chờ tới khi parse JSON xong.

## 3. `create_new` + `mode(0o600)`

```rust
tokio::fs::OpenOptions::new()
    .write(true)
    .create_new(true) // lỗi nếu file đã có: không bao giờ ghi đè file của ai khác
    .mode(0o600)      // chỉ chủ file đọc/ghi được (Unix)
    .open(&path)
```

Tên file có `pid` + một bộ đếm `AtomicU64` (`fetch_add`), nên hai lượt chạy song song không bao giờ trùng tên. `AtomicU64` là biến đếm dùng chung giữa các thread mà không cần `Mutex`.

## 4. Lỗi mà test bắt được: `flush()`

Test đầu tiên **fail**: bản chép rỗng. Lý do: `tokio::fs::File` đẩy việc ghi sang một thread nền; `write_all(...).await` xong chưa chắc dữ liệu đã nằm trong file. Phải gọi `file.flush().await`. Nếu không có test, yt-dlp thỉnh thoảng sẽ đọc file cookies rỗng. Lỗi kiểu "lúc được lúc không" này rất khó tìm trên server.

## 5. Đo trên máy thật, rồi mới chỉnh số

Có cookies rồi vẫn lỗi, nhưng là lỗi khác: `timed out after 20s`. Thay vì đoán, mình tạm tăng timeout trên Render để **đo** (22–45 s), rồi mới quyết định. Hai chỗ phải khớp nhau: server (`RESOLVE_TIMEOUT_SECS=100`) và trình duyệt (`RESOLVE_TIMEOUT_MS = 105_000` trong `static/app.js`). Nếu trình duyệt bỏ cuộc trước server, server làm xong mà không ai nhận kết quả.

Cache của yt-dlp chỉ bật cho YouTube (`--cache-dir`), vì chỉ YouTube cần tải và giải một file JavaScript lớn. Các nền tảng khác vẫn `--no-cache-dir` như cũ.

## 6. Bí mật không đi vào log

Thông báo lỗi chỉ ghi **đường dẫn** và lý do (`cannot read: No such file…`), không bao giờ ghi nội dung. Dòng log lúc khởi động cũng chỉ ghi đường dẫn. Cùng nguyên tắc với `ACCESS_KEY` và `TOKEN_KEY`.
