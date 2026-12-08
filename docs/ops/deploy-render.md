# Sổ tay: deploy PasteGo lên Render (free) + UptimeRobot

> Quyết định D29 (2026-12-08): chỉ dùng cá nhân, Render free, UptimeRobot giữ thức.
> File liên quan: [`Dockerfile`](../../Dockerfile), [`render.yaml`](../../render.yaml), [`.dockerignore`](../../.dockerignore).

## 1. Tạo service (một lần)

1. Push `master` lên GitHub (Render build từ repo).
2. Render Dashboard → **New → Blueprint** → chọn repo `Video-Downloader`. Render đọc `render.yaml`:
   - web service `pastego`, Docker, gói **free**, vùng **Singapore**, health check `/healthz`;
   - `TOKEN_KEY` do Render tự sinh (32 byte, base64); **không** đổi nó tuỳ tiện (link tải đang mở sẽ hỏng);
   - hỏi `PUBLIC_BASE_URL`: điền `https://pastego.onrender.com` (đúng tên Render cấp; có thể khác nếu tên đã có người dùng).
3. Chờ build xong (lần đầu ~5–10 phút: biên dịch Rust trên máy build của Render).
4. Kiểm tra:
   ```bash
   curl -s https://pastego.onrender.com/readyz   # {"status":"ready","tools":{...:"ok"}}
   ```
   Rồi mở trang trên S24, dán 1 link mỗi nền tảng (TikTok / Instagram / Facebook), tải thử.

Sau đó mỗi lần push `master` Render tự build + deploy lại.

## 2. UptimeRobot (giữ instance không ngủ)

Render free ngủ sau **15 phút** không có request, lần mở sau chờ ~1 phút.

1. uptimerobot.com → đăng ký (gói free).
2. **Add New Monitor**:
   - Monitor type: **HTTP(s)**
   - URL: `https://pastego.onrender.com/healthz` (hoặc `https://pastego.site/healthz` khi đã gắn tên miền)
   - Interval: **5 phút** (mức nhỏ nhất của gói free; < 15 phút là đủ)
   - Alert: email của bạn (biết khi app chết)
3. Dùng `/healthz`, **không** dùng `/readyz`: `/healthz` chỉ trả lời "process còn sống", rẻ; `/readyz` để mình tự kiểm khi cần.

**Giờ chạy:** Render cho 750 giờ free / tháng / workspace. Một service thức 24/7 ≈ 720–744 giờ → vừa đủ, **nên chỉ có 1 service free** trong workspace. Hết giờ thì Render tạm dừng mọi service free tới đầu tháng sau.

## 3. Gắn tên miền `pastego.site` (tuỳ chọn)

1. Render → service `pastego` → **Settings → Custom Domains** → thêm `pastego.site` (Render tự thêm `www`).
2. Ở nhà cung cấp DNS (vclouddns), xoá bản ghi cũ trỏ về AWS rồi thêm:
   | Loại | Tên | Giá trị |
   |---|---|---|
   | A | `@` | `216.24.57.1` (load balancer của Render) |
   | CNAME | `www` | `pastego.onrender.com` |
3. Chờ Render xác minh + cấp HTTPS, rồi đổi `PUBLIC_BASE_URL` = `https://pastego.site` và URL của UptimeRobot.

## 4. Giới hạn cần biết

- **Máy yếu**: 512 MB RAM, CPU ít. Thử local với `--memory 512m --cpus 0.5`: 6/6 link mẫu chạy, RAM ~10 MB lúc nghỉ, FB 1440p (220 MB, ghép bằng ffmpeg) xong trong ~9 s. Trên Render có thể chậm hơn.
- **IP datacenter** (Render, Singapore): nền tảng có thể chặn / đòi đăng nhập. Bị chặn thì có `EXTRACT_PROXY_URL` (chỉ bước phân tích đi qua proxy).
- **Rate limit**: app không biết IP thật sau proxy của Render (không có trong `TRUSTED_PROXIES`), nên mọi request coi như chung một IP: 10 lượt phân tích / phút, 3 lượt tải cùng lúc. Dùng một mình thì đủ.
- **Image nặng ~1 GB** (ffmpeg của Debian kéo nhiều thư viện). Chưa ảnh hưởng; tối ưu sau nếu build chậm.
- **Trang vẫn công khai** (chưa có khoá truy cập): ai có URL là dùng được. Bàn lại sau khi deploy.
- **Không có volume**: `TAKEDOWN_FILE` chưa dùng.
