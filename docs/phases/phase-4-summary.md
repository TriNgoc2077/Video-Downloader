# Phase 4 — Deploy + vận hành · Tóm tắt

> Thời gian: 2026-11-27 → 2026-12-08 · Trạng thái: **Hoàn thành một phần** (phạm vi thu hẹp theo D29, chốt hẳn ở D36 ngày 2026-12-10) · Plan: [phase-4-plan.md](phase-4-plan.md) · Sổ tay: [deploy-render.md](../ops/deploy-render.md) · Ghi chú học: [learn-rust/phase-4/](../learn-rust/README.md)

## 1. Mục tiêu

*Ban đầu (plan 2026-11-27):* đưa PasteGo lên `https://pastego.site` và **tự vận hành**. Gồm: CI build image, VM tự kéo bản mới, canary trên cổng phụ, rollback tự động, tự cập nhật yt-dlp, log giữ 7 ngày, chạy ổn định 7 ngày (4A). Sau đó lên công khai, cho Google index (4B).

*Sau khi đổi hướng (D29, 2026-12-08):* **không lên công khai**. Trang chỉ cho bạn (và có thể bạn bè, người thân) dùng, chạy trên Render free, khoá bằng link bí mật.

## 2. Kết quả theo điều kiện hoàn thành (4A, [plan §2](phase-4-plan.md))

| # | Điều kiện | Đạt? | Bằng chứng / lý do |
|---|---|---|---|
| E1 | Bảng Phase 0 cột AWS + kết luận URL CDN có gắn IP | ✅ | [phase-0-summary §3.6](phase-0-summary.md): 5/6 mẫu chạy trên IP AWS, chỉ bài ảnh FB bị đòi đăng nhập; không URL CDN nào gắn IP |
| E2 | HTTPS, `www` → gốc, chứng chỉ tự gia hạn | ✅ *(cách khác)* | Render cấp HTTPS và tự lo `www`; không dùng Caddy |
| E3 | `noindex` khi chạy thử, cổng 8080 đóng | ~ bỏ | Thay bằng khoá truy cập D30: không có cookie thì mọi đường dẫn trả `404`, trừ `/healthz`, `/readyz` |
| E4 | Log ≤ 7 ngày, không IP, không link, không `/dl/<token>` | ✅ một phần | Render (workspace Hobby) xoá log sau 7 ngày. Log **của app** không có IP / link (ADR-20), không đặt `LOG_CLIENT_IP`. Nhưng **nhật ký request của Render** có IP thật và địa chỉ trang (gồm `/dl/<token>`, `/share?text=…`, `/unlock?key=…`): ghi rõ ở trang Quyền riêng tư (D37) |
| E5 | CI mỗi lần push, image đa kiến trúc lên GHCR | ~ bỏ (D36) | Render build từ `Dockerfile` mỗi lần push `master`. Workflow `tools-check` chạy trên PR Dependabot (Phase 5) |
| E6 | Push → bản mới chạy sau canary | ~ bỏ (D36) | Render tự deploy, health check `/healthz` |
| E7 | Cố tình làm hỏng → canary trượt, bản cũ vẫn chạy | ~ bỏ (D36) | Rollback bằng tay: Render → Events → Rollback ([sổ tay §5](../ops/deploy-render.md)) |
| E8 | Canary mỗi giờ, cảnh báo | ~ bỏ (D36) | UptimeRobot ping `/healthz` 5 phút một lần, báo email khi app chết (chỉ biết app sống, không biết tải có hỏng không) |
| E9 | yt-dlp bản mới → tự build, tự deploy | ✅ *(Phase 5, cách khác)* | Dependabot mở PR, bạn merge (D31, M29) |
| E10 | Chạy ổn định 7 ngày + chỉ số | ~ bỏ (D36) | — |
| E11 | S24 mở tên miền thật, tải 3 nền tảng, cài PWA | ⏳ | Chuyển sang danh sách "Còn lại" của [Phase 5](phase-5-plan.md) §6 |
| E12 | Sổ tay vận hành + tóm tắt | ✅ | [deploy-render.md](../ops/deploy-render.md), file này |

4B (M28: bỏ `noindex`, Search Console, Core Web Vitals) **bỏ** (D29, D36).

## 3. Đã làm

- **M22 — Chạy lại Phase 0 trên AWS EC2 t4g.small** (arm64, Singapore, 2026-11-27):
  - yt-dlp / gallery-dl / curl_cffi bản ghim cài được trên arm64 (có wheel sẵn).
  - 5/6 mẫu chạy ổn định qua 3 lần lặp, 1,2–2,2 s mỗi lượt.
  - Bài ảnh Facebook: `AuthRequired`.
- **Sửa link share Facebook** (2026-11-30, `f14cd60`): bước mở link rút gọn gửi thêm `Sec-Fetch-Mode/Dest/Site`. Trước đó **mọi** link `/share/…` và `fb.watch` báo "không tìm thấy". Câu lỗi `PRIVATE_OR_LOGIN_REQUIRED` viết lại thành "Không tải được bài viết này", kèm gợi ý riêng cho ảnh FB.
- **Docker image + Render Blueprint** (D29, 2026-12-08, `8841042`):
  - `Dockerfile` hai stage, chạy bằng user không phải root.
  - `render.yaml`: free, Singapore, health check `/healthz`, `TOKEN_KEY` do Render sinh.
  - Thử local với `--memory 512m --cpus 0.5`: 6/6 link mẫu chạy, RAM ~10 MB lúc nghỉ.
- **UptimeRobot** gọi `/healthz` mỗi 5 phút để Render free không ngủ.
- **Khoá truy cập** (D30, `003ab2b`, `src/access.rs`): mở `/unlock?key=…` một lần thì trình duyệt nhận cookie `pg_access` (1 năm, giữ `sha256` của khoá). Đổi `ACCESS_KEY` là thu hồi mọi thiết bị.
- **Dọn AWS**: không còn máy. Tên miền `pastego.site` trỏ về Render.
- Đã push lên GitHub (`TriNgoc2077/Video-Downloader`); commit dùng email noreply của GitHub.

## 4. Phát hiện / bài học

- **IP datacenter không tệ như lo ngại** với TikTok / Instagram / Facebook video. Chỉ bài ảnh FB đòi đăng nhập. (Phase 5 cho thấy YouTube thì khác: IP Render bị chặn, phải dùng cookies, D33.)
- **Bộ chuyển hướng giả trong test không bắt được lỗi `Sec-Fetch-*`.** Facebook coi request thiếu các header đó là bot. Đã thêm test thật `live_facebook_share_links` (`--ignored`).
- **Pháp lý là chi phí thật** của một trang công khai: xử lý IP, chuyển dữ liệu ra nước ngoài (Luật 91), điều khoản của nền tảng. Với một trang miễn phí, không đáng gánh → chuyển sang chỉ dùng cá nhân (D29).
- **Basic Auth không hợp với PWA / Share Target**. Một cookie dài hạn mở bằng link bí mật thì gọn hơn, và không phải thêm bên thứ ba (Cloudflare Access).
- **Với một người dùng, bộ canary / rollback tự động là thừa**: hỏng thì biết ngay khi dùng, nút Rollback của Render đủ dùng.
- SSH vào VM thỉnh thoảng treo. Đây là lý do ban đầu chọn kiểu "VM tự kéo bản mới" (D27); chuyển sang Render thì không còn cần.

## 5. Quyết định mới hoặc thay đổi

| Quyết định | Lý do | Đã cập nhật tài liệu? |
|---|---|---|
| D25: AWS EC2 là host tạm | Có credit, chạy M22 ngay | ✅ PLAN.md; thay bằng D29 |
| D26: chia 4A / 4B | Không cho Google vào trước khi pháp lý xong | ✅; 4B bỏ (D36) |
| D27: VM tự kéo bản mới, cảnh báo qua GitHub issue | SSH chỉ mở cho IP nhà | ✅; bỏ (D36) |
| D28: không Cloudflare, chưa analytics, CI theo `master` | Giữ đơn giản ở 4A | ✅; Render có Cloudflare đứng trước, ghi ở trang Quyền riêng tư (D37) |
| D29: chỉ dùng cá nhân, Render free + UptimeRobot | Pháp lý (§4) | ✅ PLAN.md, deploy-render.md |
| D30: khoá truy cập bằng link bí mật | Dùng cá nhân, hợp với PWA | ✅ PLAN.md, deploy-render.md §4 |
| D36: Phase 4 dừng ở mức hoàn thành một phần | §4: phần còn lại không còn cần | ✅ PLAN.md, phase-4-plan.md, phase-3-summary §6 |

## 6. Việc còn tồn đọng

- Thử trên S24 với tên miền thật (E11): chuyển sang [phase-5-plan.md](phase-5-plan.md) §6.
- Bài ảnh Facebook không tải được trên IP datacenter: bạn chốt không cần (2026-11-30).
- `TAKEDOWN_FILE` chưa dùng (Render free không có volume). Trang Bản quyền không còn hứa "trong vòng 1 phút": chặn có hiệu lực khi máy chủ được cập nhật (D37). Khi cần: Secret File `takedown.txt` + `TAKEDOWN_FILE=/etc/secrets/takedown.txt` ([deploy-render.md §4](../ops/deploy-render.md)).
- Rate limit coi mọi request chung một IP (không đặt `TRUSTED_PROXIES` sau proxy của Render). Đủ cho dùng cá nhân.

## 7. Đầu vào cho phase tiếp theo

- Trang chạy trên Render, khoá D30: Phase 5 chỉ cần nghĩ tới **một người dùng**, không cần SEO.
- Render free: 512 MB RAM, CPU rất ít. Việc nặng CPU (ví dụ YouTube) sẽ chậm.
- IP datacenter: nền tảng mới có thể bị chặn. Đã có sẵn `EXTRACT_PROXY_URL`; cookies tài khoản phụ thêm ở Phase 5 (D33).
- Cập nhật yt-dlp chưa tự động → M29.
