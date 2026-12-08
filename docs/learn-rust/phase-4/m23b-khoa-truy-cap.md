# M23b — Khoá truy cập bằng link bí mật (D30)

Code: [`src/access.rs`](../../../src/access.rs) · test: [`tests/access_test.rs`](../../../tests/access_test.rs)

## Ý tưởng

1. Bạn mở `/unlock?key=<ACCESS_KEY>` **một lần** trên mỗi máy → server trả cookie `pg_access` (sống 1 năm) và chuyển về `/`.
2. Từ đó mọi request có cookie đúng → chạy bình thường.
3. Không có cookie → `404 Not Found` trơn, **giống hệt nhau cho mọi đường dẫn**. Người lạ không biết có trang, có khoá hay có cookie.
4. Chỉ `/healthz`, `/readyz` luôn mở (Render và UptimeRobot cần).

Không đặt `ACCESS_KEY` (lúc dev, lúc test) → cổng mở, mọi thứ như cũ.

## Vận hành: vì sao chọn cách này

| Cách | Vấn đề |
|---|---|
| Basic Auth | Chrome trên điện thoại hay quên mật khẩu khi đóng app, share target có thể bị hỏi lại |
| Cloudflare Access | Phải dời DNS sang Cloudflare, thêm một bên thứ ba ở Mỹ đứng giữa |
| **Link bí mật + cookie** | Mở khoá 1 lần, PWA và share target chạy như cũ |

**Thu hồi**: đổi `ACCESS_KEY` trên Render. Cookie chứa `sha256("pastego-access-v1:" + khoá)`, nên khoá mới → giá trị cookie mới → cookie cũ vô dụng.

## Khái niệm Rust mới

### `let … else`: lấy ra hoặc thoát sớm
```rust
let Some(secret) = &state.access.secret else {
    return next.run(request).await; // không có khoá: cổng mở
};
// từ đây `secret` chắc chắn có
```
Giống `if (!secret) return …;` trong JS, nhưng compiler **bắt buộc** nhánh `else` phải thoát (return/break), nên bên dưới không bao giờ gặp "undefined".

### Lifetime `'a`: "kết quả mượn từ đâu"
```rust
fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str>
```
Hàm trả về một mẩu chữ **nằm trong** `headers` (không copy). `'a` nói với compiler: "kết quả sống được bao lâu thì `headers` phải sống ít nhất bấy lâu". Chỉ cần ghi khi có nhiều tham số tham chiếu và compiler không đoán được kết quả mượn từ cái nào (ở đây: từ `headers`, không phải `name`).

### Chuỗi iterator: `flat_map`, `find_map`, `then_some`
```rust
headers.get_all(header::COOKIE).iter()      // mọi header Cookie
    .filter_map(|v| v.to_str().ok())        // bỏ cái không phải chữ
    .flat_map(|line| line.split(';'))       // "a=1; b=2" → "a=1", " b=2"
    .find_map(|pair| {
        let (key, value) = pair.trim().split_once('=')?;
        (key == name).then_some(value)      // true → Some(value), false → None
    })
```
- `flat_map` = `flatMap` của JS.
- `find_map` = tìm phần tử đầu tiên mà closure trả `Some`, và trả luôn giá trị đó.
- `?` bên trong closure: `split_once` trả `None` (không có `=`) thì closure trả `None` luôn.

### `Option<String>` → `Option<&str>`: `as_deref`
`AccessGate::new(config.access_key.as_deref())`: mượn chuỗi bên trong mà không copy, và không lấy mất quyền sở hữu của `config`.

## Khái niệm bảo mật / web

### So sánh "thời gian hằng số"
`==` dừng ngay ở byte khác đầu tiên. Đo thời gian trả lời thật nhiều lần thì về lý thuyết đoán được khoá **từng ký tự một**. `same_secret` luôn đi hết chuỗi:
```rust
a.iter().zip(b).fold(0u8, |diff, (x, y)| diff | (x ^ y)) == 0
```
`x ^ y` = 0 khi hai byte giống nhau; `|` gom mọi khác biệt lại; cuối cùng bằng 0 thì hai chuỗi giống hệt. (`fold` = `reduce` của JS có giá trị đầu.)

### Thuộc tính cookie
- `HttpOnly`: JS trên trang không đọc được cookie, nên lỗi XSS cũng không lấy trộm được.
- `Secure`: chỉ gửi qua HTTPS (Chrome coi `localhost` là an toàn, nên dev vẫn chạy).
- `SameSite=Lax`: trang khác không gửi kèm cookie khi gọi ngầm, nhưng vẫn gửi khi **mở trang** (GET), như lúc Android mở `/share?...` từ nút Chia sẻ.
- `Max-Age=31536000`: 1 năm.

### `303 See Other` + `Referrer-Policy: no-referrer`
Sau khi mở khoá, thanh địa chỉ và lịch sử chuyển sang `/`, không còn hiện khoá. `no-referrer` để khoá không lọt ra ngoài qua header Referer.

### `<link rel="manifest" crossorigin="use-credentials">`
Mặc định trình duyệt tải manifest PWA **không kèm cookie**. Ở chế độ riêng tư thì như vậy sẽ nhận 404, và cài PWA hỏng. `use-credentials` bảo trình duyệt gửi kèm cookie.

### Thứ tự layer
```rust
.layer(from_fn_with_state(state.clone(), limits::identify))
.layer(from_fn_with_state(state.clone(), access::gate)) // thêm sau = bọc ngoài cùng = chạy trước
```
Request bị từ chối không đi tới rate limit, handler hay log. Người lạ không để lại gì trên server của bạn.

## Thử tay
1. `openssl rand -hex 32` → đặt vào `.env` dòng `ACCESS_KEY=…`, chạy `cargo run`.
2. Mở `http://localhost:8080/`: thấy `Not Found`.
3. Mở `http://localhost:8080/unlock?key=<khoá>`: về trang chủ, dùng bình thường. DevTools → Application → Cookies: thấy `pg_access`.
4. Sửa một ký tự trong khoá ở `.env`, khởi động lại → tải lại trang: lại `Not Found` (cookie cũ hết hiệu lực).
5. Trong `same_secret`, thử đổi thành `a == b` rồi chạy `cargo test access`: test vẫn qua. Tính "thời gian hằng số" không test được bằng `assert`, nên phải đọc code mới thấy.
