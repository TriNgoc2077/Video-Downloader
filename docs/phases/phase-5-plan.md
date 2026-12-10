# Phase 5 — Mở rộng cho dùng cá nhân · Kế hoạch

> Trạng thái: **Lộ trình chốt 2026-12-09**, M29, M30, M31 (X) xong; M32–M35 (nút xoá, trang YouTube / X, tiếng Anh + tiếng Việt, §5) xong, **đã deploy 2026-12-09** · **Phase 5 hoàn thành** ([tóm tắt](phase-5-summary.md)) · Cách làm: (A) từng milestone + ghi chú ([docs/learn-rust/phase-5/](../learn-rust/phase-5/)), commit thẳng `master` (D16, D17). Mỗi bước bàn + chốt riêng trước khi làm.
> Bối cảnh: trang chỉ cho bạn (và có thể bạn bè, người thân) dùng, chạy trên Render free, khoá bằng link bí mật (D29, D30).

## 1. Lộ trình

| Thứ tự | Việc | Trạng thái |
|---|---|---|
| 1 | **M29 — Cập nhật yt-dlp / gallery-dl bằng Dependabot** | xong 2026-12-09 (PR #1 đầu tiên: yt-dlp 2026.12.6, gallery-dl 1.32.22, tools-check ✅) |
| 2 | **M30 — YouTube Shorts** (video ≤ 3 phút). Nếu IP Render bị chặn thì làm chế độ cookies (tài khoản phụ), proxy là phương án cuối | xong 2026-12-09. Render: bị chặn IP → cookies tài khoản phụ (D33, §3b), chạy được, ~35 s mỗi link |
| 3 | **M31 — X** (Threads bỏ: không công cụ nào hỗ trợ, bạn không dùng) | xong 2026-12-09 (§4). Trên Render: bài thường tải được, bài bị đánh dấu nhạy cảm thì không (cần đăng nhập, không làm cookies) |
| 4 | **M32 — Nút xoá ô nhập** | xong 2026-12-09 |
| 5 | **M33 — Trang riêng YouTube và X** (tiếng Việt) | xong 2026-12-09 |
| 6 | **M34 — Khung song ngữ + chữ ngắn** (nút `EN \| VI`) | xong 2026-12-09 |
| 7 | **M35 — Bản tiếng Anh của nội dung dài** (trang nền tảng, FAQ, hướng dẫn cài) | xong 2026-12-09, đã deploy và thử trên Render |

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

## 4. M31 — X (Twitter) (D34) · Threads bỏ

### 4.1 Đã kiểm (2026-12-09)

- **yt-dlp 2026.12.06** có extractor `twitter` (và `twitter:spaces`, `twitter:broadcast`, `twitter:amplify`, `twitter:card`… không dùng). **gallery-dl 1.32.22** có `TwitterTweetExtractor` (lấy cả ảnh lẫn video).
- **Threads: không công cụ nào hỗ trợ** (các dòng "threads" của gallery-dl là chủ đề diễn đàn: 4chan, vipergirls…).
- **Mạng ở máy nhà chặn X và Threads**: `x.com`, `api.x.com`, `video.twimg.com`, `www.threads.com` bị cắt ngay ở TLS Client Hello (`Connection reset by peer`, DNS vẫn ra IP), YouTube / Instagram bình thường → lọc theo tên miền (SNI). **Không thử tải thật ở máy này được.**

### 4.2 Bạn chốt (2026-12-09)

- **Threads: không làm** (bạn không dùng; không công cụ nào hỗ trợ). Link Threads báo "chưa hỗ trợ".
- **Thử: cách (b)**: viết code theo mã nguồn yt-dlp / gallery-dl, test bằng fixture tự dựng, rồi thử thẳng trên Render.
- 6 điểm theo đề xuất:

| # | Câu hỏi | Chốt |
|---|---|---|
| 1 | Host | `x.com`, `www.x.com`, `mobile.x.com`, `twitter.com`, `www.twitter.com`, `mobile.twitter.com`. **Không** nhận `t.co` (thêm sau nếu gặp) |
| 2 | Chuẩn hoá | `/<user>/status/<id>`, `/i/web/status/<id>` (id 1–20 chữ số, bỏ đuôi `/video/1`, `/photo/2`) → **`https://x.com/i/status/<id>`**, bỏ hết query (`s`, `t`, `a`…). Link hồ sơ, tìm kiếm… → `UNSUPPORTED_PLATFORM` |
| 3 | Công cụ | **yt-dlp trước, gallery-dl khi yt-dlp báo không có video** (`YtDlpThenGalleryDl`). Bài có cả ảnh lẫn video: chỉ lấy video |
| 4 | Giới hạn | Không có giới hạn riêng; dùng giới hạn chung (500 MB, 1 giờ). Chỉ lấy file MP4, bỏ HLS |
| 5 | Bài cần đăng nhập | `LOGIN_REQUIRED`. Cookies chỉ khi IP Render bị chặn (cùng cách D33, tài khoản phụ) |
| 6 | Ảnh | Bản gốc (`name=orig`) |

### 4.3 Đã làm

- [x] **Nhận link** (`src/platform.rs`): `Platform::X`, 6 host, `x_post_id`, trả sớm như YouTube. Test: link mẫu có `?a=…&s=19`, `twitter.com` có `?s=20&t=…`, `mobile.`, `/video/1`, `/photo/2#m`, `/i/web/status/`, `/` ở cuối; từ chối hồ sơ, tìm kiếm, id có chữ, id 21 chữ số, `t.co`, `x.com.evil.com`. yt-dlp và gallery-dl đều nhận `x.com/i/status/<id>` (đã chạy: extractor `twitter` / `TwitterTweetExtractor` nhận, rồi bị mạng cắt); `--use-extractors …,twitter` từ chối `/i/spaces/`, `/i/broadcasts/`.
- [x] **Chọn công cụ và câu lỗi** (`src/extractor/mod.rs`), lấy từ mã nguồn `yt_dlp/extractor/twitter.py` (**chưa thấy chạy thật**):
  - "No video could be found in this tweet" → `NoMedia` → chuyển sang gallery-dl.
  - "NSFW tweet requires authentication", "not authorized to view this protected tweet" → `LoginRequired`.
  - "Twitter API says: …" (bài đã xoá, tài khoản bị khoá) → `NotFound`.
  - "Could not retrieve guest token" → `Blocked`. Phải khớp **cả câu**: gallery-dl lần nào cũng in `[twitter][info] Requesting guest token`. Nếu chỉ khớp "guest token" thì bài không có ảnh/video bị báo "đang chặn" (advisor tìm ra khi rà lại).
  - Cả hai công cụ đều lỗi: với Facebook thì thành `NotFound` (Facebook trả 500 cho bài đã xoá); với X thì **giữ `Blocked`**, vì X bị chặn thì nên nói là bị chặn.
- [x] **yt-dlp** (`ytdlp.rs`): link X chạy với `--use-extractors twitter` **riêng**, các nền tảng khác giữ danh sách cũ. Lý do: bài X không có video mà có link sang trang khác thì yt-dlp đi theo link đó (`url_result(expanded_url)` trong mã). Ví dụ tweet có link YouTube sẽ trả về video YouTube mà không qua giới hạn 3 phút. Chỉ có `twitter` thì yt-dlp báo "No suitable extractor" ngay (đã chạy thử với link YouTube) → `Unsupported` → gallery-dl. Lớp thứ hai: kết quả có `extractor_key` khác `Twitter` cũng bị bỏ. Id của bài là `display_id`, tức id của bài chứ không phải id của video, để danh sách gỡ bỏ dùng đúng id trên link.
- [x] **gallery-dl** (`gallerydl.rs`): trên X, `user` và `author` là **object** (`{"name": …}`), không phải chuỗi. Struct cũ khai báo `user: Option<String>` nên serde báo lỗi, và mọi file của bài bị bỏ âm thầm. Đã đổi sang `Value`, đọc thêm `content` (chữ của bài) và `tweet_id`.
- [x] **Tải**: `twimg.com` vào danh sách CDN (`video.twimg.com`, `pbs.twimg.com`). CSP `img-src` tự lấy theo danh sách này. Danh sách gỡ bỏ nhận `x:<id>` (hoặc `twitter:<id>`).
- [x] **Chữ giao diện**: báo lỗi, gợi ý, trang chủ, FAQ (FAQ còn sót từ M30, chưa có YouTube). `app.js` nhận `x.com` / `twitter.com` trong bước kiểm nhanh. Trang pháp lý / SEO giữ nguyên, như M30.
- [x] **Test**: fixture `tests/fixtures/x_video.ytdlp.json`, `x_photos.gdl.json` **tự dựng theo mã nguồn** (4 file MP4 + HLS; 2 ảnh `name=orig`). `cargo test`, clippy, Playwright (137) xanh.
- [x] **Thử trên Render** (kết quả ở §4.3b): sau khi push và Render deploy xong, mình dán 2 link mẫu trên pastego.site bằng Claude in Chrome, đọc Logs Render, tải thử một file. Ảnh xem trước từ `pbs.twimg.com` sẽ hỏng **trong trình duyệt ở máy nhà** (mạng chặn), không phải lỗi. Sau đó bạn thử trên S24, nếu được thì thêm một link bài chỉ có ảnh.

### 4.3b Thử trên Render (2026-12-09)

- **Link 1** (`…/2130244242207645826`, video 6 s): **chạy được, không bị chặn IP, không cần cookies**. Phân tích 4,4 s, 3 cỡ 720p / 540p / 240p. Tải cả 3: đúng MP4 (`ftyp`), 445 / 269 / 124 KB, mỗi file < 0,3 s. Id lưu là id bài.
- **Link 2** (`…/2130241725197341025`, có video, X đánh dấu "nội dung nhạy cảm"): `NOT_FOUND` sau 7,7 s. Đặt tạm `RUST_LOG=info,pastego=debug` trên Render để đọc log:
  - yt-dlp: `No video could be found in this tweet`. X trả bài cho khách nhưng **bỏ phần media**.
  - gallery-dl: `'Unavailable'`. Bài trả về thiếu thông tin tác giả (`core.user_results`), xem `_tweets_single` trong gallery-dl.
- **Bạn chốt: A + B, không được thì thôi, không làm cookies (C).**
  - **A**: với X, yt-dlp `NoMedia` + gallery-dl `NotFound` → `LoginRequired` ("Không tải được bài viết này"), kèm gợi ý `hintPrivateX` ("bài bị đánh dấu nội dung nhạy cảm chỉ xem được khi đăng nhập"). Bài chỉ có chữ thì gallery-dl trả `NoMedia`, nên vẫn là `NOT_FOUND`.
  - **B**: yt-dlp không thấy video thì chạy lại một lần với `--extractor-args twitter:api=syndication` (cổng X dùng cho tweet nhúng). Chỉ khi lần hai thành công mới thay kết quả; nếu không, lỗi đầu vẫn là lý do.

- **Kết quả trên Render (`b273aca`, 2026-12-09):**
  - **A chạy đúng**: link 2 → `PRIVATE_OR_LOGIN_REQUIRED` sau 12,9 s. Giao diện hiện "Không tải được bài viết này" và gợi ý riêng cho X.
  - **B không giúp được**: log `X: syndication endpoint failed too … No video could be found in this tweet`. Cổng nhúng cũng giấu video của bài nhạy cảm.
  - Link 1 vẫn chạy (4,3 s, 720p / 540p / 240p).
  - Đã xoá `RUST_LOG` trên Render.
  - Theo bạn chốt: **dừng ở đây, không làm cookies X**. Bài nhạy cảm trên X không tải được.
  - **Đã gỡ B** (bạn chốt): lần thử lại không lấy được gì mà làm bài X không có video chậm thêm ~5 s (7,7 s → 12,9 s). Giữ A.

### 4.4 Cần để ý khi thử trên Render

- Khả năng cao nhất: X không cho khách (guest) xem từ IP datacenter → `UPSTREAM_BLOCKED` ("guest token" hoặc 403/429). Khi đó làm cookies tài khoản phụ (`X_COOKIES_FILE`, như D33). Lưu ý X hay khoá tài khoản bị nghi là bot.
- `video.twimg.com` có thể đòi `Referer` / `User-Agent` khi tải: hiện chỉ giữ `User-Agent` từ yt-dlp.
- Bài GIF của X là MP4 không tiếng, nhưng giao diện vẫn coi là có tiếng (chỉ ảnh hưởng nhãn).

## 5. M32–M35 — Nút xoá, trang YouTube / X, tiếng Anh + tiếng Việt (D35)

### 5.1 Mục đích

- **Nút xoá**: tải xong một link, quay lại dán link khác thì hiện phải tự xoá tay cả ô. Muốn bấm một lần là ô trống.
- **Trang YouTube, X**: hai nền tảng đã tải được (M30, M31) nhưng chưa có trang riêng như TikTok / Instagram / Facebook. Ít dùng nhưng vẫn làm cho chỉn chu.
- **Song ngữ**: bạn thích tiếng Anh; bạn bè, người thân có thể dùng tiếng Việt. Có nút chuyển.
- **Không cần** (trang đã khoá, D29 / D30): SEO cho bản tiếng Anh, `hreflang`, địa chỉ riêng cho từng ngôn ngữ.
- **Coi là hỏng nếu**: trang chớp từ tiếng Việt sang tiếng Anh khi mở; bản tiếng Anh lẫn câu tiếng Việt ở phần dùng hằng ngày; đổi ngôn ngữ làm mất khoá truy cập hoặc lạc trang.

### 5.2 Cách đã chọn (bạn chốt 2026-12-09)

- **Phạm vi dịch (b)**: trang chủ, 5 trang nền tảng, hướng dẫn cài, FAQ, mọi thông báo / lỗi (server và JavaScript), trang lỗi, header, footer. **Trang pháp lý** (Điều khoản, Quyền riêng tư, Bản quyền, Liên hệ) **giữ tiếng Việt**; ở bản tiếng Anh, đầu trang có một dòng "This page is available in Vietnamese only." Đã cân nhắc: (a) dịch hết (tốn công cho trang gần như không ai đọc); (c) gỡ trang pháp lý (để bàn riêng sau).
- **Cơ chế (A)**: **cùng địa chỉ, ngôn ngữ lưu trong cookie**. Đã cân nhắc: (B) địa chỉ riêng `/en/…` (chỉ có lợi cho SEO, gấp đôi route / sitemap / test); (C) JavaScript thay chữ sau khi tải (chớp chữ, rối với nội dung dài).
- **Chữ ngắn** trong một bảng Rust (thiếu bản dịch là không biên dịch được); **nội dung dài** viết thành template riêng cho từng ngôn ngữ, viết tự nhiên chứ không dịch từng câu (giữ quy tắc "mỗi trang tự viết chữ của nó").
- **Thứ tự**: M32 nút xoá → M33 trang YouTube / X (tiếng Việt) → M34 khung song ngữ + chữ ngắn → M35 nội dung dài tiếng Anh. Mỗi milestone một commit + một ghi chú học.

### 5.3 M32 — Nút xoá

- Nút ✕ tròn nhỏ ở góc trên bên phải ô nhập (`#clear-btn`, `type="button"`), **chỉ hiện khi ô có chữ** (theo sự kiện `input`, cả khi bấm Dán, khi có chữ sẵn từ `/share` và sau khi xoá). Nhãn cho trình đọc màn hình: "Xoá nội dung".
- Bấm: ô trống; xoá thông báo trong `#status` và kết quả trong `#result`; hiện lại khung gợi ý `#tip` nếu trước đó bị ẩn; đặt con trỏ vào ô (`focus()`) để dán ngay. Đang phân tích dở thì huỷ lượt đó (nếu `app.js` đã có `AbortController`, nếu chưa thì bỏ qua kết quả trả về muộn).
- Ô nhập chừa chỗ bên phải để chữ không chạy dưới nút. Vùng bấm ≥ 44 px (cho điện thoại).
- Test Playwright: nút ẩn khi trống, hiện khi gõ / dán, bấm thì ô trống + kết quả mất + con trỏ ở ô.

### 5.4 M33 — Trang YouTube và X

- Địa chỉ: **`/tai-video-youtube`** và **`/tai-video-x`**. Thêm vào `site::PAGES` (nhóm footer "Tải video"), route, template `templates/landing/youtube.html`, `x.html` theo khuôn `landing.html`, struct trong `pages.rs`, `Tool::for_platform` với ví dụ link.
  - YouTube: ví dụ `https://youtube.com/shorts/…`. Nội dung: lấy link Shorts / video; chỉ video ≤ 3 phút; 1080p và 720p; **có thể mất tới khoảng 1 phút** mới có kết quả; không tải được: video dài, riêng tư, chỉ cho hội viên, livestream đang phát. Hỏi đáp riêng (ví dụ: vì sao chỉ 3 phút, vì sao chậm, có lấy được MP3 không: chưa).
  - X: ví dụ `https://x.com/…/status/…`. Nội dung: lấy link bài (Chia sẻ → Sao chép liên kết); video nhiều cỡ, bài ảnh lấy ảnh gốc; bài vừa ảnh vừa video chỉ lấy video; không tải được: bài bị đánh dấu nhạy cảm (cần đăng nhập), tài khoản khoá, bài chỉ có chữ, link `t.co`.
  - Chữ dựa trên **những gì code làm thật** (D32, D34), không hứa điều chưa thử.
- Sửa những chỗ đang chỉ nhắc TikTok / Instagram / Facebook: tiêu đề + mô tả trang chủ, danh sách "Tải từ nền tảng khác" của cả 5 trang, dòng "không liên kết với …" ở footer (thêm Google / YouTube và X Corp.), `not-affiliated` của trang mới.
- Test Rust: hai trang trả 200, có trong footer + sitemap, tiêu đề / mô tả đúng giới hạn độ dài (test sẵn có trong `seo_test.rs` / `landing_test.rs` sẽ tự áp vào trang mới khi có trong `PAGES`).

### 5.5 M34 — Khung song ngữ + chữ ngắn

**Chọn ngôn ngữ cho mỗi request** (`src/i18n.rs`, `enum Lang { Vi, En }`):
1. Cookie **`pg_lang`** = `vi` hoặc `en` → theo cookie.
2. Không có cookie → `Accept-Language`: thẻ ngôn ngữ đầu tiên bắt đầu bằng `vi` → tiếng Việt; có thẻ khác → **tiếng Anh**.
3. Không có header hoặc header rỗng → **tiếng Việt** (như hiện nay). Test Rust không gửi header nên vẫn chạy với tiếng Việt; Playwright đã đặt `locale: 'vi-VN'`. Test tiếng Anh đặt cookie hoặc header rõ ràng.

**Nút chuyển**: chữ `EN | VI` trên header, cạnh nút sáng / tối, ngôn ngữ đang dùng in đậm. Đây là link thường tới **`/lang/en?next=<đường dẫn hiện tại>`** (hoặc `/lang/vi`): server đặt cookie `pg_lang` (1 năm, `Path=/`, `SameSite=Lax`, `HttpOnly`, `Secure` như cookie khoá truy cập) rồi trả `303` về `next`. Chạy được cả khi không có JavaScript. `next` chỉ nhận đường dẫn trong trang (bắt đầu bằng `/`, không phải `//`, không có `\`), sai thì về `/`. Route này vẫn nằm sau khoá truy cập D30 như mọi route khác. Giữ nguyên `#…` thì không cần.

**Chữ ngắn**: `struct Text` (nhãn nút, header, footer, breadcrumb, tên nhóm footer, `pg-text` cho JavaScript…) với hai hằng `VI` và `EN`. Thiếu một trường là không biên dịch được. `site::Page` có `name` / `title` / `description` cho cả hai ngôn ngữ. `ErrorCode::user_message(lang)`.
- `pg-text` (khối JSON trong `_tool.html`) render từ struct riêng có `serde::Serialize`, nên khoá trong JSON luôn đủ cho cả hai bản.
- API: câu lỗi (`error.message`) theo ngôn ngữ của request (cùng cách chọn ở trên; `app.js` gửi request cùng cookie nên tự đúng).
- Trang lỗi (404, lỗi tải mở trong trình duyệt) và `/share`: render theo ngôn ngữ của request.

**Bộ nhớ đệm trang** (`page_cache.rs`): render **mỗi trang hai bản**, khoá `(path, lang)`. ETag khác nhau theo bản. Mọi trang HTML (và câu lỗi JSON) gửi thêm **`Vary: Cookie, Accept-Language`** để trình duyệt / service worker không trả nhầm bản; `Content-Language: vi|en`.

**Trong trang**: `<html lang="vi|en">`, `og:locale` `vi_VN` / `en_US`, JSON-LD `inLanguage`. Canonical giữ một địa chỉ (không `hreflang`). Sitemap không đổi. `app.js` định dạng số theo `document.documentElement.lang` thay vì cố định `vi-VN`.

**Trang pháp lý ở bản tiếng Anh**: header / footer / breadcrumb tiếng Anh; phần nội dung giữ tiếng Việt, bọc `lang="vi"`, kèm dòng "This page is available in Vietnamese only." ở đầu.

**Trang offline**: service worker lưu sẵn **một** bản `/offline` lúc cài, nên trang này ghi **cả hai thứ tiếng** (hai câu ngắn), không phụ thuộc cookie.

**Manifest PWA**: giữ nguyên (`"lang": "vi"`, tên PasteGo không đổi theo ngôn ngữ). *Mình tự quyết: app đã cài không nên đổi tên theo cookie.*

**Template nội dung dài trong M34**: trang chủ, hướng dẫn cài, FAQ, 5 trang nền tảng **vẫn chỉ có bản tiếng Việt** cho tới M35; ở M34 bản tiếng Anh tạm dùng nội dung tiếng Việt với khung (header, ô nhập, thông báo, footer) tiếng Anh. Tức là sau M34 đã dùng được hằng ngày bằng tiếng Anh, M35 làm phần chữ dài.

**Test**: Rust: chọn ngôn ngữ (cookie, `Accept-Language` `vi-VN`, `en-US,vi;q=0.8`, không có, rỗng, cookie lạ); giới hạn độ dài + không trùng của tiêu đề / mô tả chạy cho **từng ngôn ngữ** (`seo_test.rs`); `static/*.js` không có chữ tiếng Việt ngoài comment (hiện đúng như vậy: mọi chữ hiển thị lấy từ `pg-text`), `/lang/*` đặt cookie + chặn `next` ra ngoài (`//evil.com`, `https://…`, `/\evil.com`), mỗi trang render đủ hai bản và bản tiếng Anh có `lang="en"`, câu lỗi API theo cookie, `Vary`. Playwright: bấm `EN` → chữ trên trang đổi, vẫn ở trang cũ, ô nhập / thông báo lỗi tiếng Anh; bấm `VI` trở lại.

**Đã làm khác thiết kế (M34):**
- `Secure` trên cookie `pg_lang` chỉ khi `PUBLIC_BASE_URL` là https (Render có; server test http thì không).
- Dưới 480 px chỉ hiện nút của ngôn ngữ còn lại (`EN` khi đang tiếng Việt), link cài app dùng nhãn ngắn "Cài app" / "Install": header 360 px tràn 30–90 px nếu để đủ.
- Link `EN` / `VI` không có `lang=…` (font `system-ui` đổi theo `lang`, chữ bị lệch kiểu).
- Không làm `locales/`: chữ ngắn nằm trong `src/text.rs` (struct, thiếu bản dịch = lỗi biên dịch).

### 5.6 M35 — Nội dung dài tiếng Anh

- Template tiếng Anh riêng cho: trang chủ, hướng dẫn cài, FAQ, 5 trang nền tảng (`templates/en/…`). Cùng `id` cho các mục hỏi đáp (`#link-het-han`…) để link từ trang lỗi dùng chung được.
- Viết tự nhiên bằng tiếng Anh, giữ đúng sự thật như bản tiếng Việt (giới hạn, nền tảng, cách lưu trên iPhone / Android). Tên nút trong hướng dẫn trùng với nhãn nút tiếng Anh thật trên trang (ví dụ **Paste**, **Get video**, **Save to Photos**).
- Test: mỗi trang tiếng Anh không còn chữ có dấu tiếng Việt ngoài chỗ cố ý (tên "Tiếng Việt" trên nút chuyển, ví dụ tin nhắn); mọi `id` hỏi đáp mà trang lỗi trỏ tới có ở cả hai bản FAQ.

### 5.7 Để người làm tự quyết

- Tên struct / module cụ thể, cách chia file template (`templates/en/…` hay hậu tố `.en.html`).
- Giao diện chi tiết của nút ✕ và `EN | VI` (theo kiểu nút sẵn có, cả sáng lẫn tối).
- Câu chữ tiếng Anh cụ thể.

### 5.8 Các bước (bạn chốt thiết kế 2026-12-09)

Ràng buộc chung: mọi chữ hiển thị trong JS lấy từ `pg-text`; không `style=""` (CSP); link mẫu có `?si=` / `?a=` là token giả; mỗi milestone một commit + ghi chú `docs/learn-rust/phase-5/m3x-….md` + một dòng trong `docs/learn-rust/README.md`; `cargo test`, `cargo clippy --all-targets -- -D warnings` và Playwright xanh trước mỗi commit; push chỉ khi bạn đồng ý.

Cần để ý khi review (chưa test nào nói tới): (1) bấm ✕ trong lúc đang đếm ngược sau `RATE_LIMITED` không được mở khoá nút Lấy video sớm; (2) `/lang/en` mở từ trang `/share?text=…` không mang tin nhắn sang URL mới (`next` chỉ giữ đường dẫn, bỏ query); (3) cookie `pg_lang` có giá trị lạ → coi như không có cookie; (4) ETag bản Việt gửi kèm khi đã đổi sang tiếng Anh → không được trả `304`; (5) trang lỗi tải (`/dl/…` hết hạn) mở trong trình duyệt hiện đúng ngôn ngữ.

- [x] **M32 — Nút xoá** (`templates/_tool.html`, `static/app.css`, `static/app.js`, `tests/ui/specs/resolve.spec.js`)
  - Playwright: `clear button empties the box and the result` — ẩn khi trống; hiện sau khi gõ; bấm → `input` rỗng, `#result` rỗng, `#status` rỗng, `#tip` hiện, `input` được focus, nút ẩn lại. `clear button cancels an analysis in progress` — route `/api/resolve` treo, bấm ✕ → không còn skeleton, nút Lấy video về nhãn cũ. `clear keeps the countdown` (điểm 1).
  - Code: nút `#clear-btn` trong `.slot`, hàm `clearBox()` trong `app.js` (abort `inflight`, `setBusy(false)` nếu đang bận, `current = null`, xoá `#status` / `#result`, hiện `#tip`, `focus()`), `syncClear()` gọi ở `input`, sau Dán, lúc khởi động.
- [x] **M33 — Trang YouTube, X** (`src/site.rs`, `src/routes/pages.rs`, `src/routes/mod.rs`, `templates/landing/{youtube,x}.html`, các trang landing khác, `templates/home.html`, `templates/base.html`, `tests/landing_test.rs`)
  - Hằng `site::YOUTUBE = "/tai-video-youtube"`, `site::X = "/tai-video-x"`, hai mục `Page` nhóm `Platforms`; struct `YouTubePage`, `XPage`; nhánh trong `render_site_page`.
  - Test: mỗi trang trả 200, có `<h1>` riêng, ô nhập với ví dụ đúng nền tảng, nằm trong footer của mọi trang và trong sitemap; mục "Tải từ nền tảng khác" của mỗi trang nền tảng liệt kê đủ 4 trang kia.
- [x] **M34 — Khung song ngữ** (`src/i18n.rs` mới, `src/site.rs`, `src/error.rs`, `src/routes/{pages,api,download,mod}.rs`, `src/page_cache.rs`, mọi template, `static/app.js`, `tests/i18n_test.rs` mới, `tests/seo_test.rs`, `tests/ui/specs/lang.spec.js` mới)
  - `pub enum Lang { Vi, En }`, `Lang::from_headers(&HeaderMap) -> Lang` (cookie `pg_lang` → `Accept-Language` → `Vi`), `Lang::code() -> &'static str`, `Lang::text() -> &'static Text`; `GET /lang/{vi|en}?next=` → `303` + `Set-Cookie: pg_lang=…; Path=/; Max-Age=31536000; HttpOnly; Secure; SameSite=Lax`; `safe_next(&str) -> &str`.
  - `Page` có `name` / `title` / `description` kiểu `Tr` (`vi`, `en`); `ErrorCode::user_message(self, Lang)`; `PageCache` khoá `(path, Lang)`; `Vary: Cookie, Accept-Language` + `Content-Language` trên trang và JSON lỗi.
  - Test: các trường hợp chọn ngôn ngữ + điểm 3; `next` (`/tai-video-x` giữ, `//evil.com`, `https://evil.com`, `/\evil.com`, rỗng → `/`; điểm 2); mỗi trang có `lang="en"` khi cookie `en`; điểm 4; câu lỗi API tiếng Anh với cookie `en`; điểm 5; độ dài / không trùng tiêu đề theo từng ngôn ngữ. Playwright: bấm `EN` → `html[lang=en]`, nút "Paste", vẫn ở trang cũ; lỗi "no link" tiếng Anh; bấm `VI` trở lại.
- [x] **M35 — Nội dung dài tiếng Anh** (`templates/en/…`: trang chủ, hướng dẫn cài, FAQ, 5 trang nền tảng)
  - Test: trang tiếng Anh không có chữ có dấu tiếng Việt trong `<main>` (trừ ví dụ tin nhắn); mọi `id` FAQ mà `app.js` / trang lỗi trỏ tới có ở cả hai bản.
- [x] **Cuối**: D35 trong `docs/PLAN.md` (sửa D20, dòng trạng thái), comment `locales/` trong `_tool.html`.
- [x] Push 2026-12-09; thử trên Render bằng Claude in Chrome: EN ↔ VI giữ đúng trang, `Vary` còn sau Cloudflare, lỗi tiếng Anh, nút ✕. Còn: bạn thử trên S24.

**Thêm khi làm M35:** FAQ tiếng Việt sửa câu "PasteGo không dùng cookie" (giờ có cookie ngôn ngữ và cookie mở khoá D30); câu về bản ghép và menu Chia sẻ thêm YouTube / X. Trang **Quyền riêng tư** (pháp lý, giữ nguyên theo D35) vẫn ghi "không dùng cookie": để bàn cùng chuyện gỡ trang pháp lý. → Đã chốt **giữ và sửa cho đúng** (D37, 2026-12-10).

## 6. Còn lại (2026-12-10)

- [ ] Bạn thử M32–M35 trên S24 (nút ✕, `EN | VI`, trang YouTube / X).
- [ ] Bạn thử một link X **chỉ có ảnh** (mới thử bài video).
- [ ] **Cookies YouTube** hết hạn sau vài tuần: xuất lại, thay Secret File ([deploy-render.md §6](../ops/deploy-render.md)). Việc định kỳ.
- [ ] *(Từ Phase 2)* Thử trên iPhone thật khi có máy.
