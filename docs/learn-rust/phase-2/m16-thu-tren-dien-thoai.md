# M16 — Thử trên điện thoại thật + tóm tắt

> Code của bài này: [`scripts/phone-tunnel.sh`](../../../scripts/phone-tunnel.sh), [`src/limits.rs`](../../../src/limits.rs) (dòng `trace!`), [`docs/phases/phase-2-summary.md`](../../phases/phase-2-summary.md)

M16 gần như không có Rust mới. Nó chuẩn bị để **bạn** thử trên S24 Ultra, rồi tổng kết Phase 2. Bài này giải thích:

1. Phần Rust: log có trường (`trace!` với `%`), mức log theo module bằng `RUST_LOG`.
2. Phần web: vì sao điện thoại cần HTTPS, cách tunnel đưa server ra Internet, và chuyện IP của client khi đi qua proxy.
3. Một bài học bash: `trap` không chạy khi script đang kẹt ở một lệnh chạy mãi.

---

## 1. Log có trường, bật theo module

```rust
tracing::trace!(%peer, client = %ip, "client identified");
```

- `trace!` là mức log **thấp nhất**. Mặc định (`RUST_LOG=info`) nó **không in gì** và gần như không tốn gì, nên để trong code production cũng được.
- `%peer` là viết tắt của `peer = %peer`: ghi trường `peer` bằng `Display` (`%`). Nếu dùng `?` thì ghi bằng `Debug`. Log có **trường** (không phải câu ghép sẵn), nên Phase 4 có thể lọc theo `client=…`.
- `RUST_LOG="info,pastego::limits=trace"` nghĩa là "mọi thứ ở mức `info`, riêng module `pastego::limits` ở mức `trace`". `phone-tunnel.sh` bật đúng một dòng này, để xem IP mà rate limit nhìn thấy.
- **Không bao giờ** ghi đường dẫn request ở đây: với `/dl`, đường dẫn chính là token (M4).

## 2. Bash: `trap` và `wait`

Bản đầu của `phone-tunnel.sh` kết thúc bằng `tail -f server.log | grep …` (chạy mãi). Thử dừng script bằng `timeout`: cloudflared tắt, nhưng **server vẫn chạy**. Lý do: bash chỉ chạy `trap` (hàm dọn dẹp) **sau khi lệnh đang chạy kết thúc**, mà `tail -f` không bao giờ kết thúc.

```bash
tail -f "$log/server.log" | grep … &   # chạy nền
wait $!                                # `wait` bị tín hiệu ngắt ngay → trap chạy
```

Đây là kiểu lỗi chỉ lộ ra khi **thử thật**. Script đã được chạy lại để xác nhận: sau khi dừng, cổng 8085 trống và không còn tiến trình cloudflared nào.

---

## Kiến thức web

### Secure context: vì sao `http://192.168.x.x` không đủ

Service worker, cài PWA, Share Target, đọc bộ nhớ tạm, Web Share đều chỉ chạy trong **secure context**: trang HTTPS, hoặc `localhost` (trình duyệt tin máy của chính mình). Điện thoại mở `http://192.168.1.5:8080` là một trang HTTP thường, nên các tính năng trên **biến mất một cách lặng lẽ**: không báo lỗi, chỉ là không có.

### Tunnel: HTTPS mà không cần tên miền

`cloudflared tunnel --url http://127.0.0.1:8085` mở một kết nối **từ máy bạn ra** Cloudflare và nhận một địa chỉ `https://<ngẫu-nhiên>.trycloudflare.com`. Điện thoại vào địa chỉ đó; Cloudflare chuyển request ngược về máy bạn qua kết nối kia. Không cần mở cổng router, không cần chứng chỉ. Đổi lại, địa chỉ này **công khai** khi script chạy: ai có link đều dùng được. Vì vậy chỉ bật khi thử, và giới hạn của M8 vẫn bật.

### IP của client đi qua proxy

Mọi request đến server từ `127.0.0.1` (chính cloudflared). Nếu server tin địa chỉ socket, **mọi người dùng chung một giới hạn**. M8 đã giải quyết việc này: `127.0.0.1` nằm trong `TRUSTED_PROXIES`, nên server đọc `X-Forwarded-For` do cloudflared gửi kèm.

Chạy thử ở M16: request đi vòng qua Internet vào tunnel được ghi `peer=127.0.0.1 client=<IP công khai thật>`. Như vậy giới hạn áp lên **IP của người gọi**, không phải của cloudflared. Phase 4 (Caddy) dùng đúng cơ chế này, chỉ đổi địa chỉ proxy tin cậy.

### Cố định `TOKEN_KEY` khi thử

Link tải được mã hoá bằng `TOKEN_KEY` (M4). Server khởi động lại với khoá ngẫu nhiên mới thì mọi link đã phát đều thành `INVALID_TOKEN`. Script dùng khoá trong `.env`; không có thì tạo một khoá cho **phiên chạy này** (chỉ nằm trong bộ nhớ, không ghi ra đĩa).

## Thử tay (trên S24)

1. `scripts/phone-tunnel.sh`, mở URL in ra trên S24, chạy checklist trong [phase-2-plan §5.5](../../phases/phase-2-plan.md). Ghi ✅/❌ + phiên bản Chrome.
2. Trong log, tìm dòng `client identified`: `client=` có phải IP mạng di động hoặc Wi-Fi của bạn không?
3. Cài PWA, rồi từ app TikTok bấm Chia sẻ → PasteGo. Thanh địa chỉ (nếu thấy) có còn `?text=…` không?
4. Bật chế độ máy bay, mở PasteGo từ màn hình chính. Trang nào hiện ra?

## Tự kiểm tra

- Vì sao để `trace!` trong code production mà không lo chậm?
- Nếu bỏ `127.0.0.1` khỏi `TRUSTED_PROXIES`, chuyện gì xảy ra khi hai điện thoại cùng thử qua tunnel?
- Vì sao script không ghi `TOKEN_KEY` tạm thời vào `.env` cho tiện?
