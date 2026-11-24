# Học Rust qua PasteGo

Mỗi milestone của Phase 1 có một bài ghi chú, giải thích **các khái niệm Rust xuất hiện lần đầu** trong code của milestone đó — bằng ví dụ lấy từ chính dự án.

| Bài | Milestone | Khái niệm chính |
|---|---|---|
| [M1 — Khung dự án](m1-khung-du-an.md) | M1 | Cargo, module, `struct`/`enum`, `Option`/`Result`/`?`, `match`, ownership cơ bản, trait, generic, closure, `Arc`, async/await, macro, test |
| [M2 — Nhận diện & chuẩn hoá URL](m2-nhan-dien-url.md) | M2 | `String` vs `&str`, `const`/tuple/slice, iterator, `match` trên slice, trường riêng tư, `mut`/`&mut`, trait tự định nghĩa + bản giả, builder, `Mutex`, wiremock, `#[ignore]` |
| [M3 — Extractor](m3-extractor.md) | M3 | module thư mục, `pub(crate)`, enum mang dữ liệu, serde `Deserialize`/`Value`, chạy tiến trình con, `Drop`, `Semaphore`, `timeout`, `try_join!`, struct generic + `where`, chuỗi `From` cho lỗi, lifetime `'a`, sắp xếp nhiều tiêu chí, let-chain/`let else`, `AtomicUsize` |
| [M4 — Token & tên file](m4-token.md) | M4 | mã hoá có xác thực (AEAD), tự cài `FromStr`, tự viết `Debug` để giấu bí mật, struct mượn/sở hữu cho serde, thao tác byte (`split_first`, `split_at`, XOR), UTF-8 byte vs ký tự, `matches!` với khoảng ký tự, `const fn`, khi nào dùng `expect`, đưa thời gian vào làm tham số, `#[allow]` có lý do |
| [M5 — API resolve + cache](m5-api-resolve.md) | M5 | trait object `dyn`, `Pin<Box<dyn Future>>`/`Box::pin`, blanket impl, ép kiểu `Arc<T>` → `Arc<dyn Trait>`, `pub type`, extractor của axum (`State`, `Json`, `JsonRejection`), destructuring trong tham số, `skip_serializing_if`, cache single-flight (moka), tuple, `bool::then`, log có cấu trúc, test `spawn`/`abort`/`timeout` |
| [M6 — Tải file & ghép HD](m6-download.md) | M6 | `Stream` (iterator bất đồng bộ), `unfold`, body stream + cắt kết nối khi lỗi, `'static`/`Send` cho body, `acquire_owned`, header HTTP (`HeaderName`/`HeaderValue`), closure `move`, `tokio::spawn` + `JoinHandle`, shadowing, `let … else` với enum, `OnceLock`, test với CDN giả |
| [M7 — ZIP "Tải tất cả"](m7-zip.md) | M7 | định dạng nhị phân (little-endian `to_le_bytes`, cờ bit `<<`/`\|`, `as` cắt số), struct làm sổ ghi chép, `Option::take`, `finish(self)` tiêu thụ giá trị, `mem::replace`, `BoxStream`/`.boxed()`, `Vec` làm ngăn xếp, `div_euclid`/`clamp`, CRC32, khối deflate "không nén", test bằng nhiều trình đọc độc lập (kể cả đọc tuần tự) |
| [M8 — Giới hạn & chống lạm dụng](m8-limits.md) | M8 | middleware axum (`from_fn_with_state`, `Next`, thứ tự `.layer`/`route_layer`, `merge`), request extensions + newtype, tự cài `Drop` (RAII), `HashMap::entry`, phép bit trên `u128`, `to_canonical`, `NonZeroU32`, hàm generic với nhiều trait bound, thuật toán rate limit |
| [M9 — Kiểm thử thật & đo đạc](m9-kiem-thu-that.md) | M9 | task nền (`tokio::spawn` + `interval`), biến atomic (`AtomicU8`, `Ordering`), enum ↔ số (`as u8`), `Arc<[T]>`, closure làm "nhà máy", `matches!` có điều kiện, response dạng tuple, `BTreeMap`, struct update `..Default`, bản `release` và `debug`, đo RAM qua `/proc`, `strace` |

## Cách đọc

1. Mở file code được nhắc tới bên cạnh bài ghi chú.
2. Làm phần **"Thử tay"** cuối mỗi bài — sửa code, chạy `cargo test`, xem compiler nói gì. Compiler Rust báo lỗi rất kỹ, đọc lỗi là cách học nhanh nhất.
3. Hỏi bất cứ chỗ nào chưa rõ trước khi sang milestone tiếp.

## Tài liệu ngoài (tiếng Anh, miễn phí)

- [The Rust Book](https://doc.rust-lang.org/book/) — sách chính thức, đọc chương 1–10 là đủ cho Phase 1.
- [Rust by Example](https://doc.rust-lang.org/rust-by-example/) — học qua ví dụ ngắn.
- [Rustlings](https://github.com/rust-lang/rustlings) — bài tập nhỏ chạy trong terminal.
