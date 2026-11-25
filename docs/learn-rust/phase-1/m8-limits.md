# M8 — Giới hạn & chống lạm dụng

> Code của bài này: [`src/limits.rs`](../../../src/limits.rs), [`src/lib.rs`](../../../src/lib.rs) (`build_app`), [`src/config.rs`](../../../src/config.rs) (`not_zero`), [`tests/limits_test.rs`](../../../tests/limits_test.rs)

Web công khai, không đăng nhập → ai cũng gọi được, kể cả bot. M8 thêm "bảo vệ cổng":

| Chỗ | Giới hạn | Vượt thì |
|---|---|---|
| `POST /api/resolve` | 10 lần/phút, dồn tối đa 5 lần liên tiếp | `429 RATE_LIMITED` + `Retry-After` |
| `/dl`, `/zip` | 3 lượt tải **cùng lúc** | `429 TOO_MANY_DOWNLOADS` |
| Body `/api/resolve` | ≤ 4 KB | `413 TOO_LARGE` |
| Cả lượt resolve | ≤ 30 s | `504 TIMEOUT` |

Thử với server thật: gửi 7 request liền → 5 cái đầu qua, cái thứ 6 nhận `429` + `Retry-After: 6`.

"Mỗi người" ở đây là **mỗi địa chỉ IP** (IPv6: mỗi mạng /64). Phần khó nhất của M8 không phải đếm, mà là **biết đúng IP của người gọi**.

---

## 1. Middleware: lớp lọc quanh handler

Ví von: các trạm kiểm soát trước cửa phòng. Request đi qua từng trạm; trạm nào cũng có thể **chặn lại** (trả lời luôn) hoặc **cho qua** (`next.run(request)`).

```rust
pub async fn limit_resolve(State(state): State<AppState>, request: Request, next: Next) -> Response {
    match state.limits.check_resolve(key) {
        Ok(()) => next.run(request).await,             // cho qua → handler resolve
        Err(retry_after) => too_many(ErrorCode::RateLimited, retry_after), // chặn
    }
}
```

Lắp vào router (`lib.rs`):

```rust
Router::new()
    .merge(resolve)          // nhóm route /api/resolve, có .route_layer(limit_resolve)
    .merge(downloads)        // nhóm /dl + /zip, có .route_layer(limit_streams)
    .layer(from_fn_with_state(state.clone(), limits::identify))   // bọc NGOÀI CÙNG
```

- `.layer(...)` bọc **mọi thứ đã khai báo trước nó** → lớp thêm sau cùng chạy **đầu tiên**. Vì vậy `identify` (xác định IP) đặt cuối để chạy trước mọi giới hạn.
- `.route_layer(...)` chỉ bọc các route có thật (request tới đường dẫn lạ không bị đếm).
- `.merge(...)` gộp nhiều `Router` nhỏ thành một — mỗi nhóm mang lớp riêng của nó.

## 2. Gửi thông tin giữa các lớp: "extensions" + newtype

`identify` tính ra IP, các lớp sau cần dùng. Mỗi request có một "túi đồ" (`extensions`) cất được giá trị **theo kiểu**:

```rust
pub struct ClientIp(pub IpAddr);                       // "newtype": bọc IpAddr thành kiểu mới
request.extensions_mut().insert(ClientIp(ip));         // cất vào
request.extensions().get::<ClientIp>()                 // lấy ra theo kiểu
```

Vì túi tìm đồ **theo kiểu**, nếu cất thẳng `IpAddr` thì dễ lẫn với `IpAddr` nào khác ai đó cất. Bọc thành `ClientIp` = dán nhãn riêng. Đây là mẫu **newtype**, rất hay dùng trong Rust: một struct có đúng một trường, chỉ để có kiểu riêng.

## 3. Ai đang gọi? `X-Forwarded-For` và chuyện tin ai

Ở Phase 4, điện thoại → **Caddy** (proxy) → server. Server chỉ thấy địa chỉ của Caddy. Caddy ghi IP thật vào header `X-Forwarded-For`. Nhưng **ai cũng tự viết được header đó**. Quy tắc trong `client_ip`:

1. Kết nối không đến từ proxy tin cậy (`TRUSTED_PROXIES`) → bỏ qua header, dùng địa chỉ socket.
2. Đến từ proxy → đọc header **từ phải sang trái**, bỏ qua các proxy tin cậy, lấy địa chỉ **đầu tiên không tin cậy**.

Vì sao từ phải? Caddy **nối thêm** IP thật vào cuối cái client gửi:

```
kẻ gian gửi:          X-Forwarded-For: 6.6.6.6
Caddy chuyển tiếp:    X-Forwarded-For: 6.6.6.6, 9.9.9.9   ← 9.9.9.9 là IP thật
                                       ↑ client tự bịa    ↑ Caddy viết
```

Lấy phần bên trái = tin lời kẻ gian. Code dùng `while let Some(entry) = chain.pop()` — `pop()` lấy từ **cuối** danh sách, đúng thứ tự cần.

`ip.to_canonical()`: một IPv4 có thể đến dưới dạng IPv6 "đội lốt" (`::ffff:127.0.0.1`). Chuẩn hoá trước khi so sánh, không thì proxy tin cậy bị coi là người lạ.

## 4. IPv6 /64 — làm việc với bit

Một thuê bao IPv6 thường được cả một mạng /64 (2⁶⁴ địa chỉ!) và có thể đổi địa chỉ tuỳ ý. Nếu đếm theo từng địa chỉ thì giới hạn vô nghĩa. Nên ta đếm theo 64 bit đầu:

```rust
let network = u128::from(v6) & !((1u128 << 64) - 1);
```

- IPv6 = một số 128 bit (`u128`).
- `(1 << 64) - 1` = 64 bit 1 ở nửa sau; `!` đảo lại = 64 bit 1 ở nửa **đầu**.
- `&` (AND) giữ nửa đầu, xoá nửa sau → `2001:db8:1:2:abcd::99` thành `2001:db8:1:2::`.

## 5. Tự viết `Drop` — "chỗ tải" tự trả lại

Lần đầu dự án **tự cài** trait `Drop` (M3 chỉ dùng `Drop` có sẵn của `Child`, `Semaphore`):

```rust
struct StreamSlot { counts: Arc<Mutex<HashMap<IpAddr, usize>>>, key: IpAddr }

impl Drop for StreamSlot {
    fn drop(&mut self) {
        let mut counts = self.counts.lock().expect("lock never poisoned");
        if let Some(count) = counts.get_mut(&self.key) {
            *count -= 1;
            if *count == 0 { counts.remove(&self.key); }
        }
    }
}
```

Ai giữ `StreamSlot` là đang chiếm 1 chỗ; nó bị huỷ (tải xong, lỗi, điện thoại ngắt…) là chỗ được trả — **không thể quên**. `limit_streams` đặt `slot` vào trong body response bằng `unfold`, y như ffmpeg ở M6: body sống bao lâu, chỗ bị chiếm bấy lâu.

Hai chi tiết:

- `counts.entry(key).or_insert(0)` = "lấy bộ đếm của key, chưa có thì tạo bằng 0". `*count += 1` — dấu `*` để sửa **giá trị** mà tham chiếu `count` trỏ tới.
- `Mutex` của thư viện chuẩn (không phải của tokio) vì khoá chỉ giữ trong tích tắc, **không bao giờ** giữ qua `.await`.

## 6. Giới hạn tốc độ: "xô vé"

Crate `governor` cài thuật toán GCRA. Ví von: mỗi người có một xô chứa tối đa **5 vé** (burst). Mỗi request tốn 1 vé. Cứ **6 giây** (= 60s / 10) xô được thêm 1 vé. Hết vé → `429`, và `Retry-After` = số giây tới khi có vé tiếp theo.

```rust
RateLimiter::keyed(Quota::per_minute(rate).allow_burst(burst))   // một xô cho mỗi key (IP)
self.resolve.check_key(&key)                                     // Ok = còn vé, Err = hết
```

Xô của người lâu không quay lại được dọn bằng `retain_recent()` khi danh sách quá dài, để bộ nhớ không phình mãi.

## 7. `NonZeroU32` — kiểu số không bao giờ bằng 0

`Quota::per_minute` nhận `NonZeroU32`, không nhận `u32`: compiler **bắt** ta xử lý trường hợp 0 (giới hạn 0 = chặn tất cả, chắc chắn là cấu hình sai). Ta chặn từ sớm trong `Config` bằng hàm generic:

```rust
fn not_zero<T>(key: &'static str, value: T) -> Result<T, ConfigError>
where
    T: PartialEq + Default + std::fmt::Display,   // so sánh được, có giá trị mặc định (0), in ra được
```

Một hàm dùng cho cả `u32` lẫn `usize`. `T::default()` của số là `0`.

## 8. Test: giả làm nhiều người dùng

Test gửi request **trong bộ nhớ** (không qua mạng) nên không có địa chỉ socket. `limits_test.rs` tự đặt vào túi extensions, đúng như server thật làm:

```rust
request.extensions_mut().insert(ConnectInfo(peer));   // "request này đến từ 1.1.1.1:5000"
```

Nhờ vậy một test đóng vai được nhiều người: `1.1.1.1` bị chặn còn `2.2.2.2` vẫn qua; proxy `127.0.0.1` chuyển tiếp cho `9.9.9.9`; hai địa chỉ IPv6 cùng /64 bị tính chung.

Và một bài kiểm tra "không làm hỏng gì": sau khi thêm lớp bọc body, **mọi test cũ** của `/dl` và `/zip` (Content-Length, 206, cắt kết nối khi lỗi, kill ffmpeg) vẫn qua mà **không sửa dòng assertion nào**.

---

## Thử tay

1. **429 bằng mắt**: `cargo run`, rồi chạy 7 lần:
   `curl -s -o /dev/null -D - -X POST localhost:8080/api/resolve -H 'content-type: application/json' -d '{"url":"x"}' | grep -iE "^HTTP|retry"`.
   Chờ 6 giây, thử lại — qua được mấy lần?
2. **Giả IP**: từ máy mình (`127.0.0.1` là proxy tin cậy theo mặc định), thêm `-H 'X-Forwarded-For: 1.2.3.4'`. Bị tính riêng hay chung với lần trước? Rồi sửa `.env`: `TRUSTED_PROXIES=10.0.0.1`, chạy lại — header còn tác dụng không? Vì sao?
3. **Thứ tự lớp**: trong `build_app`, chuyển dòng `.layer(from_fn_with_state(state.clone(), limits::identify))` lên **trước** `.merge(resolve)`. Chạy `cargo test --test limits_test` — test nào hỏng, vì sao?
4. **Quên trả chỗ**: trong `impl Drop for StreamSlot`, tạm xoá dòng `*count -= 1;`. Chạy `cargo test --test limits_test downloads` — đọc thông báo.
5. **Cấu hình 0**: đặt `MAX_STREAMS_PER_IP=0` trong `.env`, `cargo run` — đọc lỗi.

## Tự kiểm tra

- Vì sao đọc `X-Forwarded-For` từ **phải** sang trái?
- Một thuê bao IPv6 đổi địa chỉ mỗi request: có lách được giới hạn không? Vì sao?
- Khi nào "chỗ tải" được trả lại? Kể ít nhất 3 tình huống.
- Nhiều người dùng di động chung một IPv4 (CGNAT) thì giới hạn này gây ra vấn đề gì?
