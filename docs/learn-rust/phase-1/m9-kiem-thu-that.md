# M9 — Kiểm thử thật & đo đạc

> Code của bài này: [`src/readiness.rs`](../../../src/readiness.rs), [`src/routes/health.rs`](../../../src/routes/health.rs) (`readyz`), [`src/main.rs`](../../../src/main.rs), [`tests/health_test.rs`](../../../tests/health_test.rs), [`scripts/e2e-live.sh`](../../../scripts/e2e-live.sh), [`scripts/load-test.sh`](../../../scripts/load-test.sh)

M9 có ít code Rust mới. Phần lớn công việc là **chạy server thật với Instagram/Facebook/TikTok thật** rồi đo. Kết quả nằm ở [phase-1-summary.md](../../phases/phase-1-summary.md). Bài này giải thích:

1. Phần Rust mới: `/readyz` (task nền, biến atomic, trả response dạng tuple).
2. Cách đo: bản `release` và `debug`, đọc RAM từ `/proc`, dùng `strace` để biết chương trình có ghi file không.

---

## 1. `/healthz` và `/readyz` khác nhau thế nào?

| | Câu hỏi | Ai hỏi |
|---|---|---|
| `/healthz` | "Tiến trình còn sống, còn trả lời HTTP không?" | Dịch vụ theo dõi từ bên ngoài |
| `/readyz` | "Có **làm được việc** không?" — yt-dlp, gallery-dl, ffmpeg có chạy được không | Docker (Phase 4): chưa sẵn sàng thì chưa chuyển người dùng vào |

Cách dễ nghĩ ra nhất: mỗi lần có request `/readyz` thì chạy `yt-dlp --version`. Cách này có hai vấn đề:

- Ai gọi `/readyz` 1000 lần cũng bắt được server **sinh 3000 tiến trình**.
- Khi máy đang tải nặng, `yt-dlp --version` có thể chậm hơn thời gian chờ → `/readyz` lúc báo được, lúc báo không ("nhấp nháy").

Vì vậy ta tách việc kiểm tra khỏi việc trả lời: **một task nền kiểm tra mỗi 60 giây**, còn handler chỉ **đọc kết quả đã lưu**.

## 2. Task nền: `tokio::spawn` + `interval`

```rust
pub fn spawn_checks(&self, interval: Duration) -> tokio::task::JoinHandle<()> {
    let readiness = self.clone();              // bản sao rẻ (chỉ là một Arc)
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(interval);
        loop {
            ticker.tick().await;               // lần đầu chạy ngay, sau đó chờ đủ 60 s
            readiness.check_now().await;
        }
    })
}
```

- `tokio::spawn` chạy một việc **song song** với server, giống thuê thêm một người làm riêng việc đó. `loop` không bao giờ dừng: task sống đến khi tiến trình tắt.
- `async move` **chuyển quyền sở hữu** `readiness` vào trong task (đã gặp ở M6). Task có thể sống lâu hơn hàm `spawn_checks`, nên nó phải **sở hữu** dữ liệu của mình chứ không được mượn.
- `main.rs` gọi `state.readiness.spawn_checks(CHECK_INTERVAL)`. Test **không** gọi hàm này mà gọi thẳng `check_now().await` một lần, để kết quả không phụ thuộc vào thời gian.

## 3. Biến atomic: chia sẻ mà không cần khoá

Task nền **ghi** kết quả, còn nhiều request **đọc** cùng lúc. Ở M8 ta dùng `Mutex`. Ở đây dữ liệu chỉ là một con số nhỏ, nên có cách nhẹ hơn: **biến atomic**. Đọc và ghi một atomic luôn diễn ra trọn vẹn, không ai thấy được giá trị "ghi dở", nên không cần khoá.

```rust
status: AtomicU8,                                        // một byte dùng chung an toàn

tool.status.store(ToolStatus::Ok as u8, Ordering::Relaxed);    // ghi
ToolStatus::from_u8(t.status.load(Ordering::Relaxed))          // đọc
```

- Atomic chỉ chứa **số**, không chứa được `enum`. Vì vậy ta đổi enum thành số bằng `as u8` (`Unknown` = 0, `Ok` = 1, `Failed` = 2, theo thứ tự khai báo) và đổi ngược lại bằng một `match` trong `from_u8`.
- `Ordering::Relaxed` nghĩa là "chỉ cần chính giá trị này đúng, không cần đồng bộ thứ tự với các biến khác". Đủ dùng ở đây vì mỗi công cụ được đọc độc lập. (`Ordering` là chủ đề nâng cao; gặp code cần thứ tự giữa nhiều biến thì dùng `Mutex` cho dễ.)
- `AtomicUsize` đã xuất hiện ở M3 (bộ đếm `calls` của `FakeExtractor`). Ở đây là cùng ý tưởng, chỉ khác kích thước.

## 4. `Arc<[Tool]>` — mảng chia sẻ, kích thước cố định

```rust
tools: Arc<[Tool]>,
...
tools: Arc::new([ tool("yt-dlp", …), tool("gallery-dl", …), tool("ffmpeg", …) ]),
```

`Arc<Vec<Tool>>` cũng chạy được, nhưng danh sách này **không bao giờ đổi** sau khi tạo. `Arc<[Tool]>` (một *slice*, M2) nói rõ điều đó và bớt một lớp bọc. Rust tự chuyển `Arc<[Tool; 3]>` thành `Arc<[Tool]>`, giống việc chuyển `Arc<T>` thành `Arc<dyn Trait>` ở M5.

`let tool = |name, program, version_arg| Tool { … };` là một **closure dùng làm "nhà máy"**: viết cách tạo `Tool` một lần, gọi 3 lần, không phải lặp lại `AtomicU8::new(...)`.

## 5. `matches!` có điều kiện

```rust
matches!(
    tokio::time::timeout(CHECK_TIMEOUT, child).await,
    Ok(Ok(status)) if status.success()
)
```

`timeout(...)` trả về `Result<Result<ExitStatus, io::Error>, Elapsed>`, tức hai lớp lồng nhau:

- lớp ngoài: có kịp trong 10 s không;
- lớp trong: có chạy được chương trình không.

`Ok(Ok(status)) if status.success()` nghĩa là "kịp giờ, chạy được, **và** thoát với mã 0". Mọi trường hợp khác đều là `false`. Phần `if` sau mẫu gọi là *match guard*.

## 6. Response là một tuple

```rust
pub async fn readyz(State(state): State<AppState>) -> (StatusCode, Json<Ready>) {
    ...
    (code, Json(body))
}
```

axum biết biến `(mã trạng thái, body)` thành response. Không cần tự tạo `Response`: cùng một handler trả được 200 hoặc 503 tuỳ giá trị `code`.

`BTreeMap` (thay vì `HashMap`) giữ các khoá **theo thứ tự chữ cái**, nên JSON lần nào cũng ra giống nhau:

```json
{"status":"ready","tools":{"ffmpeg":"ok","gallery-dl":"ok","yt-dlp":"ok"}}
```

## 7. Test: "struct update syntax"

```rust
let config = Config {
    ytdlp_path: program.into(),
    gallerydl_path: program.into(),
    ffmpeg_path: program.into(),
    ..Config::default()        // các trường còn lại lấy từ giá trị mặc định
};
```

Test dùng `true` (chương trình luôn thoát mã 0) và `false` (luôn thoát mã 1) làm "công cụ giả". Không cần cài gì thêm mà vẫn thử được cả trường hợp "chạy được" lẫn "lỗi".

---

## 8. Đo đạc: vài điều cần biết

### `debug` và `release`

| | `cargo build` / `cargo test` | `cargo build --release` |
|---|---|---|
| Biên dịch | nhanh | chậm (~1 phút lần đầu) |
| Tối ưu | không | có |
| Dùng để | phát triển, test | **đo RAM/tốc độ**, chạy thật |

Số đo trên bản debug không nói lên gì: bản debug có thể tốn RAM và CPU gấp nhiều lần. Vì vậy hai script đều dùng `target/release/pastego`.

### RAM của một tiến trình: `/proc/<pid>/status`

Linux cho đọc thông tin mọi tiến trình dưới dạng file:

```bash
grep VmRSS /proc/$(pgrep -f target/release/pastego)/status
# VmRSS:   15448 kB   ← RAM thật đang dùng
```

`load-test.sh` đọc giá trị này mỗi 0,5 s và lấy **đỉnh của từng vòng**. Nếu đỉnh tăng đều qua các vòng thì đó là dấu hiệu rò rỉ bộ nhớ (*memory leak*). Sau khi tải xong, RAM không trở về mức ban đầu là chuyện bình thường: bộ cấp phát giữ lại bộ nhớ để dùng tiếp.

Lượt "client chậm" (`LOAD_RATE=1M`) dùng nhiều RAM hơn (~35 MB so với ~15 MB). Lý do: CDN gửi nhanh hơn tốc độ điện thoại đọc, nên server phải giữ phần chênh lệch. Con số **không tăng mãi** nhờ *backpressure*: stream của Rust chỉ lấy chunk tiếp theo khi chunk trước đã được gửi đi (M6, `unfold`).

### `strace`: xem chương trình làm gì với hệ điều hành

Mọi lần mở file đều phải nhờ hệ điều hành qua một *system call* (`openat`). `strace` in ra các lời gọi đó:

```bash
strace -f -e trace=openat ./target/release/pastego
# openat(AT_FDCWD, "/dev/null", O_RDWR|O_CLOEXEC) = 3
```

- `-f`: theo dõi cả tiến trình con (yt-dlp, ffmpeg…).
- Mở để ghi thì có cờ `O_WRONLY`, `O_RDWR` hoặc `O_CREAT`. E3 lọc đúng những dòng có các cờ này: chỉ thấy `/dev/null`, nghĩa là **không có file media nào chạm vào đĩa**.

---

## Thử tay

1. **`/readyz` bằng mắt**: `cargo run`, rồi `curl -s localhost:8080/readyz`. Ngay khi vừa khởi động, có lúc nào thấy `unknown` không?
2. **Công cụ hỏng**: trong `.env`, đặt `FFMPEG_PATH=/khong/co`, chạy lại, `curl -i localhost:8080/readyz`. Mã HTTP là gì? Server có in đường dẫn trong JSON không? Còn trong log thì sao? Vì sao log được còn JSON thì không?
3. **e2e một link**: `cargo build --release && scripts/e2e-live.sh ig_reel`. Đọc cột `CATEGORY`: dòng nào là `video_hd`, và script nhận ra bằng cách nào? (Gợi ý: header `Accept-Ranges`.)
4. **Bỏ atomic**: đổi `status: AtomicU8` thành `status: u8`, sửa dòng `tool.status.store(…)` thành `tool.status = status as u8;` (và dòng `load` thành `t.status`), rồi `cargo build`. Đọc lỗi: vì sao không gán được khi chỉ có `&self`?
5. **Đo debug và release**: chạy `cargo run` (bản debug), tải một file lớn, đọc `VmRSS`; làm lại với `./target/release/pastego`. Chênh nhau bao nhiêu?

## Tự kiểm tra

- Vì sao `/readyz` không chạy `yt-dlp --version` ngay trong handler?
- `Ordering::Relaxed` đủ dùng ở đây vì sao? Khi nào nên dùng `Mutex` thay cho atomic?
- Khi đo RAM, vì sao phải dùng bản `release`, và vì sao so **đỉnh từng vòng** chứ không so `VmHWM`?
- Lỗi "only available for registered users" của Facebook chỉ lộ ra khi chạy thật. Test offline có bắt được không? Cần gì để bắt sớm hơn? (Gợi ý: canary ở Phase 4.)
