# Phase 5 — Mở rộng cho dùng cá nhân · Tóm tắt

> Thời gian: 2026-12-09 → 2026-12-10 · Trạng thái: **Hoàn thành** (còn thử tay trên S24, §6) · Plan: [phase-5-plan.md](phase-5-plan.md) · Ghi chú học: [learn-rust/phase-5/](../learn-rust/README.md)

## 1. Mục tiêu

Trang chỉ dùng cá nhân (D29, D30), nên Phase 5 làm những gì **bạn dùng thật**:
- yt-dlp luôn mới;
- thêm YouTube Shorts và X;
- tiếng Anh + tiếng Việt có nút chuyển;
- vài chỗ cho dễ dùng (nút xoá, trang riêng cho nền tảng mới).

Không làm: SEO cho bản tiếng Anh, Threads, proxy dân dụng.

## 2. Kết quả theo milestone

| Milestone | Đạt? | Bằng chứng |
|---|---|---|
| M29 — Dependabot cập nhật yt-dlp / gallery-dl (D31) | ✅ | PR #1 đầu tiên: yt-dlp 2026.12.6, gallery-dl 1.32.22, workflow `tools-check` ✅, merge → Render deploy. Log có dòng `tool ready` kèm phiên bản |
| M30 — YouTube Shorts ≤ 3 phút (D32) | ✅ | Trên Render (có cookies): Shorts 38 s ra kết quả, 1080p 16,3 MB và 720p 9,1 MB; tải cả 4 file của 2 link mẫu đủ dung lượng, đúng MP4 |
| M30b — Cookies tài khoản phụ (D33) | ✅ | Log `YouTube cookies on`; hết "Sign in to confirm you're not a bot" |
| M31 — X (D34) | ✅ | Link 1 (video): 4,3 s, 720p / 540p / 240p, tải cả 3 đúng MP4. Link 2 (bài nhạy cảm): `PRIVATE_OR_LOGIN_REQUIRED` với gợi ý riêng cho X (đúng như đã chốt) |
| M32 — Nút xoá ô nhập | ✅ | Playwright (ẩn / hiện, huỷ lượt đang phân tích, giữ đếm ngược); thử trên Render bằng Chrome |
| M33 — Trang `/tai-video-youtube`, `/tai-video-x` | ✅ | Test Rust: 200, footer, sitemap, tiêu đề / mô tả đúng giới hạn |
| M34 — Khung song ngữ `EN \| VI` (D35) | ✅ | Test chọn ngôn ngữ, `next` chặn `//evil.com`, ETag theo ngôn ngữ, câu lỗi API tiếng Anh; Playwright bấm `EN` / `VI`. Trên Render: giữ đúng trang, `Vary` còn sau Cloudflare |
| M35 — Nội dung dài tiếng Anh | ✅ | Test: trang tiếng Anh không lẫn chữ tiếng Việt; mọi `id` FAQ có ở cả hai bản |

**Test (chạy lại 2026-12-10):** `cargo test` **288 qua**, 0 trượt, 9 bỏ qua (test mạng thật `#[ignore]`). Playwright **158 qua, 1 bỏ qua** (`android` + `iphone` + `desktop`).

## 3. Đã làm

- **M29:** `tools-versions.txt` → `requirements.txt`; `.github/dependabot.yml` (nhóm `extract-tools`); workflow `tools-check` build image và chạy `--version`. Sổ tay [deploy-render.md §5](../ops/deploy-render.md).
- **M30:**
  - `Platform::YouTube` nhận mọi dạng link video, chuẩn hoá về `watch?v=ID`.
  - Giới hạn 3 phút (`TOO_LONG`); chọn 1080p + 720p H.264, tiếng gốc không DRC.
  - Image có **Deno**.
  - Module `src/stream/chunked.rs`: tải hình theo khúc 10 MB rồi đưa vào stdin của ffmpeg.
- **M30b:**
  - `YOUTUBE_COOKIES_FILE` (Secret File trên Render). Mỗi lượt chép sang `/tmp` (`600`), xong thì xoá.
  - Câu "not a bot" thành `UPSTREAM_BLOCKED`.
  - Timeout 90 / 100 s, trang chờ 105 s, yt-dlp có cache riêng cho YouTube.
  - Biến `YOUTUBE_PLAYER_CLIENT` giữ lại để thử sau.
- **M31:**
  - `Platform::X` (6 host, không nhận `t.co`). yt-dlp chỉ chạy extractor `twitter`; không có video thì chuyển sang gallery-dl (ảnh gốc).
  - `user` / `author` của gallery-dl đổi sang kiểu `Value`.
  - Bài nhạy cảm báo "cần đăng nhập". Lần thử qua cổng nhúng (syndication) đã làm rồi gỡ (`e638472`).
- **M32–M35:**
  - Nút ✕.
  - Hai trang nền tảng mới.
  - `src/i18n.rs`, `src/text.rs` (struct chữ ngắn, thiếu bản dịch là lỗi biên dịch), `templates/en/…`.
  - Cookie `pg_lang`, route `/lang/{vi|en}`, bộ nhớ đệm trang hai bản, `Vary`, `Content-Language`, middleware dịch lỗi JSON.
- **Tài liệu:**
  - README tiếng Anh; system-design cập nhật cho X và EN+VI.
  - Mỗi milestone một ghi chú trong `docs/learn-rust/phase-5/` (8 bài).

## 4. Phát hiện / bài học

- **YouTube trên máy yếu:**
  - Không có Deno, hoặc tải cả file một lần, thì YouTube bóp còn ~450 KB/s và hay cắt kết nối giữa chừng. Tải theo khúc 10 MB: 33 MB về trong 1,2 s.
  - Có Deno thì có thêm format 18 (360p sẵn hình + tiếng), dễ che mất 720p. Vì vậy YouTube bỏ qua file progressive.
- **IP Render bị YouTube chặn**, phải dùng cookies tài khoản phụ. Có cookies thì mỗi link mất ~35 s: Deno giải thử thách ~19 s trên CPU 0,1. Client `visionos` nhanh hơn nhưng **không nhận cookies**. Muốn nhanh hơn thì phải lên gói trả phí hoặc host mạnh hơn.
- **X giấu media của bài nhạy cảm** với khách, kể cả qua cổng tweet nhúng. Lần thử lại chỉ làm chậm thêm ~5 s, nên đã gỡ.
- **Phải khớp cả câu lỗi**: gallery-dl lần nào cũng in "Requesting guest token". Nếu chỉ khớp "guest token" thì bài X chỉ có chữ bị báo là "đang chặn".
- **yt-dlp đi theo link trong tweet** (`url_result`). Vì vậy X phải chạy với `--use-extractors twitter` riêng, nếu không thì một tweet có link YouTube sẽ lách qua giới hạn 3 phút.
- `tokio::fs::File` ghi trong nền: thiếu `flush()` thì yt-dlp có thể đọc phải file cookies rỗng.
- Mạng ở máy nhà chặn X theo SNI. Code X viết theo mã nguồn công cụ và fixture tự dựng, thử thật trên Render. Cách này chạy được.
- Song ngữ cùng địa chỉ (cookie) gọn hơn `/en/…` khi không cần SEO. Trả giá: cần `Vary` và bộ nhớ đệm theo ngôn ngữ.

## 5. Quyết định mới hoặc thay đổi

| Quyết định | Lý do | Đã cập nhật tài liệu? |
|---|---|---|
| D31: Dependabot cập nhật yt-dlp / gallery-dl, bạn merge | Xem trước được; thay phần tự rebuild của D8 / M26 | ✅ PLAN.md, deploy-render.md §5 |
| D32: YouTube chỉ ≤ 3 phút, 1080p + 720p H.264, Deno, tải theo khúc | Máy yếu, dùng cho Shorts | ✅ PLAN.md, phase-5-plan §3 |
| D33: Cookies tài khoản phụ cho YouTube | IP Render bị chặn | ✅ PLAN.md, deploy-render.md §6 |
| D34: X qua yt-dlp → gallery-dl; Threads bỏ | Không công cụ nào hỗ trợ Threads | ✅ PLAN.md, phase-5-plan §4 |
| D35: Tiếng Anh + tiếng Việt cùng địa chỉ, cookie `pg_lang` | Không cần SEO; không chớp chữ | ✅ PLAN.md, system-design, README |
| D37: Trang pháp lý giữ, sửa cho đúng | Có cookie mới, nền tảng mới, Render + Cloudflare | ✅ PLAN.md; trang sửa ở commit riêng |

## 6. Việc còn tồn đọng

- [ ] Bạn thử M32–M35 trên S24 (nút ✕, `EN | VI`, trang YouTube / X).
- [ ] Thử một link X **chỉ có ảnh**.
- [ ] **Cookies YouTube** hết hạn sau vài tuần: xuất lại, thay Secret File ([deploy-render.md §6](../ops/deploy-render.md)).
- [ ] *(Từ Phase 2)* Thử trên iPhone thật.
- Đã biết, chấp nhận: bài X nhạy cảm không tải được (không làm cookies X); YouTube ~35 s mỗi link mới; bài GIF của X được coi là có tiếng (chỉ sai nhãn).

## 7. Đầu vào cho sau này (chưa có kế hoạch)

Ý tưởng, không cam kết:
- MP3 từ YouTube (FAQ đang trả lời là "chưa");
- cookies X cho bài nhạy cảm (bạn đã chốt không làm);
- proxy dân dụng nếu IG / FB / TikTok bắt đầu chặn IP Render;
- host mạnh hơn nếu YouTube chậm quá;
- nâng Deno bằng tay khi yt-dlp báo cần bản mới (Dependabot không theo dõi).
