# M1 — Khung dự án

> Code của bài này: [`Cargo.toml`](../../../Cargo.toml), [`src/main.rs`](../../../src/main.rs), [`src/lib.rs`](../../../src/lib.rs), [`src/config.rs`](../../../src/config.rs), [`src/error.rs`](../../../src/error.rs), [`src/routes/`](../../../src/routes/), [`tests/health_test.rs`](../../../tests/health_test.rs)

M1 làm một việc nhỏ: server chạy được, trả lời `GET /healthz`, mọi đường dẫn lạ đều trả lỗi JSON, tắt êm khi bấm Ctrl+C. Nhưng nó chứa gần như **mọi khái niệm nền tảng** của Rust — các milestone sau chỉ dùng lại.

---

## 1. Cargo — "npm/pip của Rust"

- **Cargo** vừa là công cụ build, vừa quản lý thư viện, vừa chạy test.
- Một thư viện Rust gọi là **crate**. Thư viện bên ngoài khai báo trong `Cargo.toml`:

```toml
[dependencies]
axum = "0.8.9"                                         # web framework
tokio = { version = "1.54.1", features = ["full"] }    # "features" = bật thêm phần tuỳ chọn của crate
```

- `[dev-dependencies]` = thư viện chỉ dùng khi chạy test.
- Lệnh hay dùng:

| Lệnh | Làm gì |
|---|---|
| `cargo build` | Biên dịch |
| `cargo run` | Biên dịch rồi chạy |
| `cargo test` | Chạy toàn bộ test |
| `cargo fmt` | Tự định dạng code cho đẹp, thống nhất |
| `cargo clippy` | "Thầy giáo khó tính": chỉ ra chỗ viết chưa chuẩn |

> Ví dụ thật ở M1: clippy bắt lỗi `len() > 0` và gợi ý viết `!is_empty()` — rõ nghĩa hơn. Code vẫn đúng, nhưng dự án quy định clippy phải sạch.

## 2. Tổ chức code: `main.rs`, `lib.rs`, `mod`, `pub`, `use`

- **`main.rs`**: điểm bắt đầu chương trình (hàm `main`). Ở đây chỉ làm việc "khởi động".
- **`lib.rs`**: phần thư viện, chứa mọi thứ còn lại. Tách ra để thư mục `tests/` dùng lại được đúng app thật.
- **`mod`** khai báo một module (≈ một file / thư mục):

```rust
// lib.rs
pub mod config;   // -> src/config.rs
pub mod routes;   // -> src/routes/mod.rs (thư mục có file mod.rs)
```

- **`pub`** = công khai. Mặc định mọi thứ trong Rust là **riêng tư** — phải ghi `pub` thì module khác mới thấy.
- **`use`** = import, để gọi tên ngắn:

```rust
use std::time::Duration;           // từ thư viện chuẩn (std)
use crate::config::Config;         // "crate" = gốc dự án của mình
use pastego::{AppState, build_app}; // main.rs gọi thư viện của chính dự án bằng tên crate
```

## 3. `struct` và `enum` — tự định nghĩa kiểu dữ liệu

**`struct`** = gom nhiều trường lại (giống class không có kế thừa):

```rust
pub struct Config {
    pub bind_addr: SocketAddr,
    pub max_streams_per_ip: usize,   // usize = số nguyên không âm
    pub extract_proxy_url: Option<String>,
    // ...
}
```

**`enum`** = một giá trị là **một trong các lựa chọn** cố định:

```rust
pub enum ErrorCode {
    InvalidUrl,
    NotFound,
    RateLimited,
    // ...
}
```

Enum của Rust mạnh hơn nhiều ngôn ngữ khác: mỗi lựa chọn có thể mang dữ liệu riêng (sẽ gặp ở M3: `Source::Muxed { video, audio }`).

**`impl`** = gắn hàm (method) vào kiểu:

```rust
impl ErrorCode {
    pub fn status(self) -> StatusCode { ... }   // gọi: ErrorCode::NotFound.status()
}
```

`Self` (chữ S hoa) = "chính kiểu đang viết impl". `self` (chữ s thường) = "giá trị đang gọi method".

## 4. `match` — rẽ nhánh "không được bỏ sót"

```rust
match self {
    Self::NotFound => StatusCode::NOT_FOUND,
    Self::TokenExpired => StatusCode::GONE,
    // ...
}
```

Điểm hay: nếu sau này thêm một `ErrorCode` mới mà quên xử lý trong `match`, **chương trình không biên dịch được**. Compiler nhắc bạn mọi chỗ cần sửa — rất hữu ích khi dự án lớn dần.

## 5. Không có `null`, không có exception: `Option`, `Result`, `?`

Đây là điểm khác biệt lớn nhất so với Python/JS/Java.

**`Option<T>`** = "có thể có, có thể không":

```rust
pub extract_proxy_url: Option<String>,  // Some("http://...") hoặc None
```

Bạn **không thể** vô tình dùng một giá trị `None` như thể nó có — compiler bắt phải xử lý cả 2 trường hợp.

**`Result<T, E>`** = "thành công với giá trị `T`, hoặc thất bại với lỗi `E`". Hàm có thể lỗi thì trả về `Result`:

```rust
pub fn from_env() -> Result<Self, ConfigError> { ... }
```

**Dấu `?`** = "nếu lỗi thì trả lỗi về ngay cho hàm gọi mình, nếu OK thì lấy giá trị ra":

```rust
let config = Config::from_env()?;              // lỗi cấu hình -> main dừng và in lỗi
let listener = TcpListener::bind(addr).await?; // cổng đã bị chiếm -> dừng
```

So với try/catch: lỗi đi qua **giá trị trả về**, nên nhìn chữ ký hàm là biết hàm có thể lỗi hay không.

**`.unwrap()`** = "tôi chắc chắn là OK, nếu không thì cho chương trình crash". Chỉ dùng trong **test** (crash = test fail, đúng ý). Code chính của dự án tránh dùng.

## 6. Ownership — "mỗi giá trị có đúng một chủ"

Rust không có garbage collector. Thay vào đó, compiler theo dõi **ai sở hữu** mỗi giá trị; khi chủ hết phạm vi, giá trị được giải phóng.

Hai kiểu chuỗi bạn sẽ thấy nhiều:

| Kiểu | Nghĩa | Ví dụ trong M1 |
|---|---|---|
| `String` | Chuỗi **sở hữu**, có thể sửa, nằm trên heap | `public_base_url: String` |
| `&str` | **Mượn** để đọc một chuỗi của ai đó | `fn lookup(key: &str)` |
| `&'static str` | Chuỗi viết sẵn trong code, sống suốt chương trình | `fn user_message(self) -> &'static str` |

- Dấu **`&`** = mượn (borrow): "cho tôi xem, tôi không lấy luôn".
- **`.clone()`** = tạo bản sao riêng khi thật sự cần.
- **`"abc".to_string()`** = biến `&str` thành `String` sở hữu.

Ở M1 bạn chỉ cần nhớ ý này. Các milestone sau (stream dữ liệu, chia sẻ giữa nhiều request) sẽ gặp ownership rõ hơn.

## 7. Trait — "hợp đồng năng lực"

Trait ≈ interface: định nghĩa "kiểu này **làm được** gì".

- **`Default`**: "có giá trị mặc định" → `Config::default()`.
- **`From<A> for B`**: "đổi được A thành B" → nhờ đó `?` tự đổi `ErrorCode` thành `AppError`.
- **`IntoResponse`** (của axum): "biến được thành HTTP response" → handler trả `AppError` là axum tự tạo response JSON + mã lỗi.

```rust
impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        // ... tạo (status, Json(body))
    }
}
```

**`#[derive(...)]`** = nhờ compiler tự viết trait giúp:

```rust
#[derive(Debug, Clone, Serialize)]
```

- `Debug`: in được ra để debug (`{:?}`).
- `Clone`: sao chép được bằng `.clone()`.
- `Serialize` (crate serde): biến thành JSON được. Thêm `#[serde(rename_all = "SCREAMING_SNAKE_CASE")]` để `PrivateOrLoginRequired` thành `"PRIVATE_OR_LOGIN_REQUIRED"`.

## 8. Generic — viết một lần, dùng cho nhiều kiểu

```rust
fn parse_or<T>(lookup: ..., key: &'static str, default: T) -> Result<T, ConfigError>
where
    T: FromStr,                  // T phải "đọc được từ chuỗi"
    T::Err: std::fmt::Display,   // và lỗi khi đọc phải in ra được
```

Một hàm `parse_or` dùng cho cả số (`usize`, `u64`), địa chỉ (`SocketAddr`), đường dẫn (`PathBuf`). Phần `where` là **điều kiện** kiểu `T` phải thoả — compiler kiểm tra lúc biên dịch, không tốn gì lúc chạy.

## 9. Closure — hàm viết tại chỗ

```rust
Self::from_lookup(|key| std::env::var(key).ok())
```

`|key| ...` là một hàm nhỏ không tên (giống lambda / arrow function). Ở đây: "cho tôi tên biến, tôi trả về giá trị biến môi trường".

Tại sao làm vậy? Để **test** đưa vào một môi trường giả, không đụng biến môi trường thật:

```rust
let cfg = Config::from_lookup(env(&[("BIND_ADDR", "0.0.0.0:9000")])).unwrap();
```

`impl Fn(&str) -> Option<String>` trong chữ ký nghĩa là "nhận bất kỳ hàm nào có dạng: nhận `&str`, trả `Option<String>`".

## 10. `Arc` — chia sẻ một giá trị cho nhiều nơi

Server xử lý hàng trăm request cùng lúc, request nào cũng cần đọc `Config`. Không thể mỗi request giữ một bản sao (tốn), cũng không thể "cho mượn" vì không biết request nào xong trước.

**`Arc<Config>`** = con trỏ **đếm số người đang dùng**: `.clone()` chỉ tăng bộ đếm (rất rẻ), khi người cuối cùng dùng xong thì `Config` mới được giải phóng. "A" = *atomic*, an toàn khi nhiều luồng dùng cùng lúc.

```rust
pub struct AppState {
    pub config: Arc<Config>,
}
```

## 11. async/await và tokio

Server phải **chờ** rất nhiều: chờ request, chờ yt-dlp, chờ CDN gửi dữ liệu. `async` cho phép "trong lúc chờ việc A thì làm việc B", không cần mỗi request một luồng hệ điều hành.

- `async fn` = hàm có thể tạm dừng để chờ.
- `.await` = "chờ ở đây, trong lúc đó cho việc khác chạy".
- **tokio** = "bộ điều phối" (runtime) chạy các việc async. `#[tokio::main]` biến `main` thành async.

Trong `main.rs` có 3 công cụ async đáng nhớ:

| Công cụ | Ví von | Dùng để |
|---|---|---|
| `tokio::spawn(...)` | Giao việc cho một nhân viên chạy song song | Chạy server ở nền |
| `oneshot::channel()` | Một tờ giấy nhắn chỉ gửi được 1 lần | Báo server "dừng nhận khách mới" |
| `tokio::select!` | Chờ nhiều việc, việc nào xong trước thì xử lý việc đó | Chờ "server lỗi" hoặc "có tín hiệu tắt" |

Luồng tắt server:

```
Ctrl+C / SIGTERM ─► gửi tin nhắn dừng ─► server ngừng nhận kết nối mới
                                        └► chờ tối đa 10s cho các lượt tải đang chạy ─► thoát
```

## 12. Macro — dấu `!`

Thứ gì có dấu `!` là **macro**: code sinh ra code lúc biên dịch.

- `env!("CARGO_PKG_VERSION")` — chèn phiên bản trong `Cargo.toml` vào lúc biên dịch.
- `tracing::info!(%addr, "PasteGo listening")` — ghi log có trường `addr`.
- `tokio::select! { ... }`, `assert_eq!(a, b)`, `vec![...]`.

## 13. Test

Rust có sẵn test, không cần cài framework:

- **Unit test** nằm ngay trong file code, trong khối `#[cfg(test)] mod tests { ... }` (chỉ biên dịch khi chạy test). Ví dụ: `config.rs`, `error.rs`.
- **Integration test** nằm trong thư mục `tests/`, dùng dự án như người ngoài. Ví dụ `tests/health_test.rs` dựng app thật và gửi request **trong bộ nhớ** (không mở cổng mạng) bằng `.oneshot()`.
- `#[test]` cho test thường, `#[tokio::test]` cho test async.

---

## Thử tay

1. **Chạy server**: `cargo run`, rồi ở terminal khác: `curl localhost:8080/healthz`. Bấm Ctrl+C và xem log "shutdown signal received… bye".
2. **Đổi cổng**: sửa `BIND_ADDR=127.0.0.1:9090` trong `.env`, chạy lại. Thử giá trị sai (`BIND_ADDR=abc`) và đọc thông báo lỗi.
3. **Thêm trường cho `/healthz`**: thêm `name: &'static str` vào struct `Health` trong `src/routes/health.rs`, trả về `"PasteGo"`. Chạy `cargo test` — test vẫn qua chứ? Thêm một dòng `assert_eq!(body["name"], "PasteGo")` vào test.
4. **Cảm nhận `match`**: thêm `Banned,` vào `enum ErrorCode` rồi chạy `cargo build`. Đọc lỗi compiler — nó chỉ đúng 2 chỗ cần bổ sung. (Xong thì xoá đi.)
5. **Cảm nhận `?`**: trong `main.rs`, xoá dấu `?` sau `Config::from_env()` rồi build. Compiler nói gì về kiểu `Result<Config, ConfigError>` so với `Config`?

## Tự kiểm tra

- Vì sao `extract_proxy_url` là `Option<String>` mà không phải `String`?
- Dấu `?` làm gì? Khác `.unwrap()` ở đâu?
- Tại sao `AppState` dùng `Arc<Config>` thay vì `Config`?
- `detail` trong `AppError` có được gửi cho người dùng không? Vì sao?
