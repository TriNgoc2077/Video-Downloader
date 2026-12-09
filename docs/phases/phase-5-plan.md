# Phase 5 — Mở rộng cho dùng cá nhân · Kế hoạch

> Trạng thái: **Lộ trình chốt 2026-12-09**, đang làm M29 · Cách làm: (A) từng milestone + ghi chú ([docs/learn-rust/phase-5/](../learn-rust/phase-5/)), commit thẳng `master` (D16, D17). Mỗi bước bàn + chốt riêng trước khi làm.
> Bối cảnh: trang chỉ cho bạn (và có thể bạn bè, người thân) dùng, chạy trên Render free, khoá bằng link bí mật (D29, D30).

## 1. Lộ trình

| Thứ tự | Việc | Trạng thái |
|---|---|---|
| 1 | **M29 — Cập nhật yt-dlp / gallery-dl bằng Dependabot** | xong 2026-12-09 (PR #1 đầu tiên: yt-dlp 2026.12.6, gallery-dl 1.32.22, tools-check ✅) |
| 2 | **M30 — YouTube Shorts** (video ≤ 3 phút). Nếu IP Render bị chặn thì làm chế độ cookies (tài khoản phụ), proxy là phương án cuối | xong ở local 2026-12-09. Render: bị chặn IP → cookies (D33, §3b), chờ bạn upload cookies |
| 3 | X và Threads (bạn ít dùng; Threads làm theo tài liệu, có lỗi xử lý sau) | chưa bàn chi tiết |
| 4 | Tiếng Anh **và** tiếng Việt, có nút chuyển (bạn thích tiếng Anh; bạn bè, người thân có thể dùng) | chưa bàn chi tiết |

Link mẫu bạn gửi (2026-12-09):
- YouTube: `https://youtube.com/shorts/iUhKSn4tEgk?si=abcdEFGHijklMNOP`, `https://youtube.com/shorts/WPpEtqrUGjI?si=qrstUVWXyz012345`
- X: `https://x.com/ishtwts/status/2130244242207645826?a=FakeShareToken0001x&s=19`, `https://x.com/TxmwP4MYZnZ1kPO/status/2130241725197341025?a=FakeShareToken0002x&s=09`

## 2. M29 — Cập nhật công cụ bằng Dependabot (D31)

**Mục đích:** yt-dlp và gallery-dl luôn mới để IG / FB / TikTok đổi cách chạy thì trang vẫn chạy; bạn xem trước, bấm merge là lên.

**Cách đã chọn (B):** Dependabot mở Pull Request, bạn merge. Đã cân nhắc:
- (A) GitHub Action tự sửa phiên bản rồi commit thẳng `master`: hoàn toàn tự động nhưng bạn không được xem trước.
- (C) Bỏ ghim, cài bản mới nhất mỗi lần container khởi động: không biết đang chạy bản nào, image không tái tạo được. Loại.

**Quyết định:**
- `tools-versions.txt` → **`requirements.txt`** ở gốc repo (tên chuẩn để Dependabot chắc chắn nhận ra). Chỉ sửa chỗ còn dùng: `Dockerfile`, `scripts/dev-setup.sh`. Tài liệu cũ (summary Phase 0/1, plan Phase 1/4, ghi chú M22) **giữ nguyên tên cũ** vì là ghi chép lịch sử.
- `.github/dependabot.yml`: hệ `pip`, thư mục `/`, kiểm **mỗi ngày**, **chỉ** `yt-dlp` và `gallery-dl`, gộp chung một nhóm `extract-tools` (mỗi lúc tối đa một PR). `curl_cffi` không theo dõi.
- `.github/workflows/tools-check.yml`: chạy trên PR (và chạy tay) khi `requirements.txt` hoặc `Dockerfile` đổi; build Docker image, chạy `yt-dlp --version` và `gallery-dl --version` trong image. Không thử tải thật (IP GitHub hay bị IG/FB chặn).
- Server ghi phiên bản công cụ vào log mỗi khi một công cụ chuyển sang chạy được (lúc khởi động, hoặc hồi phục sau lỗi), để xem trên log Render là biết bản đang chạy.
- Không làm: Dependabot cho Cargo / Docker base image; thử tải thật trong CI.

### Các bước

- [x] **Task 1 — Ghi phiên bản công cụ vào log** (`src/readiness.rs`)
  - Hàm thuần `fn first_line(output: &[u8]) -> Option<String>`: dòng đầu không rỗng của stdout, bỏ khoảng trắng hai đầu, cắt tối đa 100 ký tự; `None` nếu không có.
  - Unit test: `b"2026.10.26\n"` → `Some("2026.10.26")`; `b"ffmpeg version 8.0.1 Copyright…\nbuilt with…"` → dòng đầu; `b""` và `b"\n  \n"` → `None`; chuỗi dài 300 ký tự → 100 ký tự.
  - Kiểm tra công cụ lấy stdout thay vì bỏ đi; khi trạng thái **đổi từ khác `Ok` sang `Ok`** thì `tracing::info!(tool, version, "tool ready")`. Không log lại mỗi phút.
  - `cargo test` xanh (gồm `tests/health_test.rs`), `cargo clippy -- -D warnings` sạch.
- [x] **Task 2 — Đổi tên file ghim + Dependabot + workflow kiểm tra**
  - `git mv tools-versions.txt requirements.txt`, sửa chú thích đầu file (cách cập nhật mới: merge PR của Dependabot).
  - Sửa `Dockerfile`, `scripts/dev-setup.sh`.
  - Tạo `.github/dependabot.yml`, `.github/workflows/tools-check.yml`.
  - Kiểm: `scripts/dev-setup.sh` chạy được; `docker build` ở local ra image chạy được hai lệnh `--version`; YAML hợp lệ.
- [x] **Task 3 — Tài liệu**
  - `docs/PLAN.md`: sửa dòng trạng thái, mục tiêu (§1) cho khớp D29, ngày cập nhật; thêm **D31**; Phase 5 trỏ về file này.
  - `docs/ops/deploy-render.md`: mục "Cập nhật yt-dlp".
  - Ghi chú học `docs/learn-rust/phase-5/m29-dependabot.md` + dòng trong `docs/learn-rust/README.md`.
- [x] **Task 4 — Commit, hỏi bạn rồi push**; kiểm trên GitHub tab *Insights → Dependency graph → Dependabot* rằng Dependabot đọc được `requirements.txt`.

### Điều cần để ý khi review
- Dependabot giữ nguyên extra `[default]` trong `yt-dlp[default]==…` khi nâng phiên bản.
- Workflow không chạy cho PR chỉ sửa tài liệu (lọc `paths`).
- Log phiên bản không lộ đường dẫn cấu hình ra ngoài (chỉ trong log server, như cảnh báo cũ).

## 3. M30 — YouTube Shorts (D32)

**Thử ở máy nhà (2026-12-09, yt-dlp 2026.12.06), 2 link bạn gửi:**
- Phân tích được, 1080×1920, 64 s và 133 s. Thumbnail ở `i.ytimg.com`.
- **Không có file nào sẵn cả hình và tiếng**: luôn phải ghép bằng ffmpeg (đường `Source::Muxed` đã có). 1080p H.264 + AAC ≈ 15–33 MB.
- Nhiều bản tiếng: tiếng gốc (`language_preference` 10, ghi chú "original (default)") và bản YouTube tự lồng tiếng (−1); thêm bản "DRC" (nén âm lượng) trùng bitrate.
- yt-dlp cần **Deno** để giải thử thách JavaScript của YouTube; thiếu Deno thì vẫn chạy nhưng bị bóp ~450 KB/s.
- Link `googlevideo.com` có tham số `ip=`: gắn với IP máy phân tích. Không sao vì server vừa phân tích vừa tải. Link chuyển hướng 2 lần (302) sang máy chủ `googlevideo.com` khác.
- `--use-extractors youtube` chỉ nhận video (link kênh `@…` bị từ chối).
- **Chưa biết**: IP Render có bị đòi đăng nhập không. Biết khi deploy và bạn thử trên S24.

**Quyết định (bạn chốt 2026-12-09):**
- Nhận **mọi dạng link video YouTube** (`/shorts/ID`, `watch?v=ID`, `youtu.be/ID`, `/embed/ID`, `/live/ID`; host `youtube.com`, `www.`, `m.`, `youtu.be`), chuẩn hoá về `https://www.youtube.com/watch?v=ID`. Link YouTube không có mã video (kênh, playlist) → `UNSUPPORTED_PLATFORM`.
- **Giới hạn 3 phút** cho YouTube; dài hơn → mã lỗi mới `TOO_LONG` ("chỉ hỗ trợ video ngắn").
- Lựa chọn tải: **1080p H.264 + AAC** (mặc định) và **720p H.264 + AAC**, cả hai ghép bằng ffmpeg. Không đưa AV1 / VP9.
- Tiếng: ưu tiên `language_preference` cao nhất (tiếng gốc), rồi bản không phải DRC, rồi bitrate.

**Các bước:**
- [x] Task 1 — Nhận link (`src/platform.rs`): `Platform::YouTube`, host, chuẩn hoá, test ở `tests/platform_test.rs` (shorts có `?si=`, youtu.be, watch có `&list=`, m.youtube, kênh bị từ chối, mã video sai độ dài).
- [x] Task 2 — Chọn định dạng (`src/extractor/select.rs`, `ytdlp.rs`): extractor `youtube`, `language_preference`, giới hạn 3 phút (`TOO_LONG`), ưu tiên H.264 khi cùng độ phân giải, khi không có file progressive thì đưa tối đa 2 cỡ ghép. Fixture `tests/fixtures/yt_short.ytdlp.json` (từ link 1, đã làm sạch). Test: 1080p rồi 720p, cả hai H.264, tiếng là bản gốc, không DRC; IG/FB/TikTok không đổi.
- [x] Task 3 — Cho phép tải: `googlevideo.com`, `ytimg.com` vào danh sách CDN; `https://i.ytimg.com` vào CSP `img-src`; `youtube` trong danh sách gỡ bỏ (takedown); chữ giao diện nhắc YouTube.
- [x] Task 4 — Image: thêm Deno (`COPY --from=denoland/deno:bin-2.9.8`), `tools-check` chạy `deno --version`. Thử trong container: phân tích + tải 2 link, đo tốc độ.
- [x] Task 5 — Tài liệu: D32, sổ tay, ghi chú học M30; README tiếng Anh. Commit, hỏi bạn rồi push, bạn thử trên S24.

**Phát hiện khi làm (2026-12-09):**
- **Có Deno thì YouTube trả thêm format 18** (360p, sẵn hình + tiếng). Nếu để nguyên, 360p thành lựa chọn mặc định và che mất 720p. Vì vậy YouTube **bỏ qua file progressive** (`select.rs`).
- Thử trong container (có Deno): **3/4 lượt tải bị cắt giữa chừng** (`Connection reset by peer`, file 51 s thay vì 64 s). ffmpeg `-reconnect` cho ra file đủ nhưng vẫn chậm (35 MB / 68 s). Lấy theo khúc `Range` 10 MB thì 33 MB về trong 1,2 s. ffmpeg (5.1 trong image, 8.0 ở máy) không có tuỳ chọn tải theo khúc.
- → Module mới **`src/stream/chunked.rs`**: server tự tải **hình** theo khúc 10 MB (chỉ với `googlevideo.com`) rồi ghi vào **stdin của ffmpeg** (`-i pipe:0`); **tiếng** (< 3 MB với 3 phút) ffmpeg vẫn tự lấy. Tải xong chỉ được coi là thành công khi **cả ffmpeg lẫn phần tải theo khúc** đều thành công, nếu không thì cắt kết nối như các lỗi giữa chừng khác.
- Kết quả (container giới hạn 512 MB RAM, 0,5 CPU như Render): 1080p 16 MB / 1,8 s, 35 MB / 4,7 s; 720p dưới 1,1 s; cả 4 file đủ độ dài; RAM ~96 MB.
- Tiếng: video 1 có 5 bản `140-*`: 2 bản tiếng Anh do YouTube lồng (một bản còn ghi "default"), 2 bản tiếng Việt gốc giống nhau, 1 bản DRC. Chọn đúng bản gốc không DRC.
- Test giao diện (Playwright) chạy với `ACCESS_KEY` rỗng: `.env` ở máy có khoá thì mọi trang trả 404 (lỗi có từ D30, sửa luôn).

## 3b. M30b — Cookies YouTube khi IP Render bị chặn (D33)

**Thử trên Render bằng Chrome (2026-12-09):** cả 2 link Shorts trả `500 INTERNAL` sau ~4,5 s. Log Render: `ERROR: [youtube] <id>: Sign in to confirm you’re not a bot. Use --cookies-from-browser or --cookies …`. Ở máy nhà cùng link chạy bình thường → IP datacenter bị chặn, không phải lỗi code. Câu này không khớp mẫu nào nên rơi vào `Other` → `INTERNAL`.

**Bạn chốt (2026-12-09):**
- Thêm "sign in to confirm", "not a bot" vào nhóm `Blocked` (`src/extractor/mod.rs`) → người dùng thấy "Nền tảng đang tạm chặn".
- Chế độ cookies: `YOUTUBE_COOKIES_FILE` (config), chỉ link YouTube mới có `--cookies`. Mỗi lượt chép file sang `/tmp/pastego-cookies-<pid>-<n>.txt` (`600`, `create_new`), xoá khi xong (`Drop`). Lý do: yt-dlp ghi lại cookie jar khi thoát, Secret File của Render chỉ đọc, và các lượt chạy song song không được dẫm lên nhau.
- Tài khoản **phụ**, bạn tự tạo và tự xuất cookies (sổ tay [deploy-render.md §6](../ops/deploy-render.md)).

**Đã làm:** test phân loại với câu lỗi thật, test dòng lệnh (`--cookies` trước `--`, chỉ YouTube), test bản chép (`600`, đúng nội dung, bị xoá), test file thiếu. Khi viết test lộ ra lỗi thật: `tokio::fs::File` ghi trong nền, thiếu `flush()` thì yt-dlp có thể đọc file rỗng. Thử server local với file cookies chỉ đọc: phân tích được, không còn file tạm.

**Thử với cookies thật (2026-12-09):** log `YouTube cookies on`, hết bị chặn, nhưng bị cắt ở 20 s (`TIMEOUT`). Tạm đặt `EXTRACT_TIMEOUT_SECS=90`, `RESOLVE_TIMEOUT_SECS=100` trên Render → phân tích được: link 1 hơn 45 s, link 2 22,6 s. Tải cả 4 file (1080p/720p × 2) đủ dung lượng, đúng MP4: 16,3 MB / 10 s, 9,1 MB / 3,3 s, 35 MB / 43 s, 16,5 MB / 7,5 s.

**Sửa tiếp (bạn chốt):** YouTube dùng `--cache-dir /tmp/pastego-ytdlp-cache` thay cho `--no-cache-dir` (các nền tảng khác giữ nguyên), giao diện chờ 105 s (trước 40 s, thấp hơn thời gian thật) và hiện "Video YouTube có thể mất tới 1 phút…", 2 biến timeout ghi vào `render.yaml`.

**Đo sau khi có cache (2026-12-09):** 35,8 s và 34,8 s, cache gần như không giúp. Tái hiện trong container: 0,1 CPU 37–42 s, 0,5 CPU 7–8 s. Trong ~40 s: Python nạp yt-dlp ~5 s, **Deno giải thử thách ~19 s**, m3u8 ~3 s. Client `visionos` không cần giải: 14,5 s ở 0,1 CPU, có 1080p/720p H.264 + tiếng. Link `visionos` tải theo khúc 10 MB vẫn nhanh (7–15 MB/s), tải cả file bị bóp ~0,5 MB/s (hình đã đi theo khúc nên không sao; tiếng 2–3 MB có thể chậm thêm vài giây).
→ Biến `YOUTUBE_PLAYER_CLIENT` (kiểm ký tự: chỉ tên client, không chèn thêm extractor-args được). Bạn chốt: thử `visionos` trên Render, không được thì giữ mức ~35 s.

**Kết quả `visionos` trên Render (2026-12-09):** cả 2 link `NOT_FOUND` sau 7–11 s. Lý do (mã yt-dlp `_video.py`): khi đã đăng nhập bằng cookies, client không có `SUPPORTS_COOKIES` bị bỏ qua, `visionos` là một trong số đó. Đã xoá biến trên Render, quay về client mặc định: dán link Shorts trên giao diện → kết quả sau **38 s**, dòng "Video YouTube có thể mất tới 1 phút…" hiện lúc chờ, có 1080p (16,3 MB) và 720p (9,1 MB). Bạn chấp nhận mức ~35 s. Cách nhanh hơn còn lại: gói Render trả phí (~0,5 CPU → ~8 s) hoặc host khác mạnh hơn.
