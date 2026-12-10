# Sổ tay: deploy PasteGo lên Render (free) + UptimeRobot

> Quyết định D29 (2026-12-08): chỉ dùng cá nhân, Render free, UptimeRobot giữ thức.
> File liên quan: [`Dockerfile`](../../Dockerfile), [`render.yaml`](../../render.yaml), [`.dockerignore`](../../.dockerignore).

## 1. Tạo service (một lần)

1. Push `master` lên GitHub (Render build từ repo).
2. Render Dashboard → **New → Blueprint** → chọn repo `Video-Downloader`. Render đọc `render.yaml`:
   - web service `pastego`, Docker, gói **free**, vùng **Singapore**, health check `/healthz`;
   - `TOKEN_KEY` do Render tự sinh (32 byte, base64); **không** đổi nó tuỳ tiện (link tải đang mở sẽ hỏng);
   - hỏi `ACCESS_KEY` (D30): tạo bằng `openssl rand -hex 32`, dán vào; **giữ ở trình quản lý mật khẩu**;
   - hỏi `PUBLIC_BASE_URL`: điền `https://pastego.onrender.com` (đúng tên Render cấp; có thể khác nếu tên đã có người dùng).
3. Chờ build xong (lần đầu ~5–10 phút: biên dịch Rust trên máy build của Render).
4. Kiểm tra:
   ```bash
   curl -s https://pastego.onrender.com/readyz   # {"status":"ready","tools":{...:"ok"}}
   ```
   Rồi mở trang trên S24, dán 1 link mỗi nền tảng (TikTok / Instagram / Facebook), tải thử.

5. **Mở khoá từng thiết bị** (một lần): mở `https://<site>/unlock?key=<ACCESS_KEY>` trên S24 (và máy tính nếu muốn). Trang chuyển về `/`, từ giờ dùng bình thường (cookie sống 1 năm). Thiết bị chưa mở khoá chỉ thấy `Not Found`.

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
- **Khoá truy cập (D30)**: không có cookie thì mọi đường dẫn trả `404`, trừ `/healthz`, `/readyz`.
  - *Thêm service đã có sẵn*: Render → `pastego` → **Environment** → thêm `ACCESS_KEY` → Save (Render tự deploy lại) → mở link `/unlock` như bước 5.
  - *Thu hồi* (mất máy, lộ link): đổi `ACCESS_KEY` → mọi cookie cũ hết hiệu lực → mở khoá lại các máy còn dùng.
  - *Lỡ xoá dữ liệu trình duyệt / cài lại PWA*: mở lại link `/unlock` trong Chrome, rồi mới cài PWA.
  - Link `/unlock` có khoá nằm trong URL: có thể hiện trong log HTTP của Render (chỉ bạn xem được) và lịch sử trình duyệt. Đừng gửi link qua kênh người khác đọc được.
  - Bỏ `ACCESS_KEY` = trang lại mở cho mọi người.
- **Không có volume**: `TAKEDOWN_FILE` chưa dùng. Khi có yêu cầu gỡ hợp lệ: Render → **Environment → Secret Files** → `takedown.txt` (mỗi dòng `nền-tảng:id`, lấy bằng `scripts/takedown-key.sh <link>`), đặt `TAKEDOWN_FILE=/etc/secrets/takedown.txt` → Save (Render deploy lại), rồi trả lời email. Trang Bản quyền chỉ hứa "có hiệu lực khi máy chủ được cập nhật" (D37).
- **Nhật ký request của Render** ghi IP thật và địa chỉ đầy đủ (gồm `/share?text=…`, `/dl/<token>`), giữ 7 ngày. Trang Quyền riêng tư nói rõ điều này (D37); đổi gói hay host thì xem lại trang đó.
- **YouTube (M30, D32)**: chỉ video ≤ 3 phút. Cần **Deno** trong image (`COPY --from=denoland/deno:bin-…` trong `Dockerfile`; Dependabot **không** tự nâng bản này, nâng tay khi yt-dlp báo cần bản mới). **IP Render bị YouTube chặn** ("Sign in to confirm you're not a bot", thấy 2026-12-09) → dùng cookies tài khoản phụ, xem §6. Khi bị chặn, trang báo "nền tảng đang chặn" (`UPSTREAM_BLOCKED`), log có `code=UpstreamBlocked`.
  - Kiểm nhanh trên Render: **Logs** tìm `muxed download started` có `googlevideo.com`; lỗi giữa chừng có dòng `chunked video failed midway`.

## 5. Cập nhật yt-dlp / gallery-dl (Dependabot, M29)

Phiên bản ghim trong [`requirements.txt`](../../requirements.txt). Dependabot ([`.github/dependabot.yml`](../../.github/dependabot.yml)) kiểm PyPI **thứ Hai → thứ Sáu, 7:00 giờ VN**. Có bản mới của `yt-dlp` hoặc `gallery-dl` thì nó mở **một** Pull Request `chore(tools): bump the extract-tools group …`.

1. GitHub (hoặc app GitHub trên điện thoại) báo có PR. Chờ dấu ✅ của workflow **tools-check**: image build được, hai công cụ chạy được, server báo `ready`.
2. (Tuỳ chọn) đọc release notes yt-dlp mà Dependabot dán sẵn trong PR, xem có dòng nào về Instagram / Facebook / TikTok.
3. Bấm **Merge pull request**. Render tự build + deploy (~5–10 phút).
4. Kiểm: Render → `pastego` → **Logs**, tìm dòng `tool ready` có `"version":"…"` mới. Dán thử một link.
5. Ở máy local: `git pull` rồi `scripts/dev-setup.sh` để `.venv` cùng bản.

**Bản mới làm hỏng việc tải:** Render → `pastego` → **Events** → bản deploy trước → **Rollback**. Sau đó `git revert <commit của PR>` và push, để lần build sau không mang bản lỗi quay lại. Dependabot sẽ mở PR mới khi có bản sửa.

**Muốn nâng ngay, không chờ lịch:** GitHub → **Insights → Dependency graph → Dependabot** → dòng `requirements.txt` → **Check for updates**. Hoặc sửa tay `requirements.txt`, commit, push.

## 6. Cookies YouTube (tài khoản phụ, D33)

YouTube chặn IP datacenter của Render bằng câu "Sign in to confirm you're not a bot". Cách gỡ: cho yt-dlp dùng cookies của **một tài khoản YouTube phụ** (đừng dùng tài khoản chính: YouTube có thể khoá tài khoản dùng cho việc này). Cookies **chỉ** gửi cho YouTube, không gửi cho TikTok / Instagram / Facebook.

**Xuất cookies** (theo hướng dẫn của yt-dlp, mục "Exporting YouTube cookies" trong wiki "Extractors"):
1. Mở **cửa sổ ẩn danh** mới, đăng nhập tài khoản phụ vào YouTube.
2. Cũng trong tab đó, mở `https://www.youtube.com/robots.txt` (để tab chỉ còn trang này).
3. Xuất cookies của `youtube.com` ra file định dạng **Netscape** (`cookies.txt`), ví dụ bằng extension "Get cookies.txt LOCALLY" (cho phép chạy trong ẩn danh), **hoặc** `yt-dlp --cookies-from-browser chrome --cookies youtube-cookies.txt` (với hồ sơ Chrome riêng cho tài khoản phụ).
4. **Đóng cửa sổ ẩn danh ngay**, không mở lại YouTube bằng phiên đó. Nếu phiên còn mở, YouTube sẽ xoay cookies và file vừa xuất hết hạn nhanh.
5. File chứa phiên đăng nhập: **không** commit, **không** gửi qua chat. Xoá bản trên máy sau khi upload.

**Đưa lên Render:**
1. Render → `pastego` → **Environment** → **Secret Files** → **Add Secret File**: tên `youtube-cookies.txt`, dán nội dung file → Save.
2. Cùng trang, biến `YOUTUBE_COOKIES_FILE` = `/etc/secrets/youtube-cookies.txt` (Blueprint đã khai báo sẵn; nếu thiếu thì thêm tay) → Save. Render tự deploy lại.
3. Kiểm: **Logs** có dòng `YouTube cookies on`. Nếu thấy `YOUTUBE_COOKIES_FILE does not exist` thì tên Secret File không khớp.
4. Dán một link Shorts trên điện thoại: phải ra kết quả và tải được.

**Khi nào làm lại:** trang lại báo "nền tảng đang chặn" với link YouTube (log `UpstreamBlocked` + "Sign in to confirm") → cookies hết hạn hoặc tài khoản phụ bị đăng xuất → xuất lại và thay Secret File. Thường vài tuần một lần.

**Thời gian (đo 2026-12-09, máy free):** có cookies thì một link YouTube mới mất **20–45 s** để phân tích (Deno giải thử thách JavaScript trên CPU rất yếu). Vì vậy `EXTRACT_TIMEOUT_SECS=90`, `RESOLVE_TIMEOUT_SECS=100` (trong `render.yaml`), trang chờ 105 s và hiện "Video YouTube có thể mất tới 1 phút…". yt-dlp giữ cache cho YouTube ở `/tmp/pastego-ytdlp-cache` (JavaScript player + kết quả giải), nên link sau nhanh hơn. Deploy lại thì cache mất, link đầu tiên lại chậm. Tải 1080p: 16 MB ~10 s, 35 MB ~43 s.

**`YOUTUBE_PLAYER_CLIENT`** (thử 2026-12-09): Deno giải thử thách chiếm ~19 s trong ~40 s ở 0,1 CPU. Client `visionos` không cần giải (~14,5 s ở máy nhà) **nhưng không hỗ trợ cookies**: có cookies thì yt-dlp bỏ qua nó ("Skipping client … does not support cookies") và link báo `NOT_FOUND`. Không cookies thì IP Render bị chặn. → Trên Render **không đặt** biến này (thử 2026-12-09, đã xoá). Biến vẫn giữ để thử client khác sau này; client phải có `SUPPORTS_COOKIES` trong yt-dlp. Hiện tại: ~35–38 s mỗi link YouTube mới. Cache `--cache-dir` không giúp nhiều (35,8 s → 34,8 s) vì phần nặng là CPU.

**Cách app dùng file:** mỗi lượt phân tích YouTube chép file sang `/tmp` (quyền `600`), đưa `--cookies <bản chép>` cho yt-dlp, xong thì xoá. Lý do: yt-dlp ghi lại cookies khi kết thúc, mà Secret File chỉ đọc được, và hai lượt chạy cùng lúc không được ghi chồng lên nhau. Bước tải từ `googlevideo.com` không cần cookies (link đã ký sẵn). Bỏ chế độ: xoá biến `YOUTUBE_COOKIES_FILE`.
