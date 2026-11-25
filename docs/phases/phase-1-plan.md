# Phase 1 — Backend lõi (Rust) · Kế hoạch

> Trạng thái: **Hoàn thành** (M1–M9, [tóm tắt](phase-1-summary.md)) · Lập: 2026-11-23 · Cách làm: (A) từng milestone + ghi chú học Rust ([docs/learn-rust/phase-1/](../learn-rust/phase-1/)), commit thẳng `master`
> Dựa trên: [system-design.md](../system-design.md) v0.2, [phase-0-summary.md](phase-0-summary.md)

## 1. Mục tiêu và phạm vi

Một server Rust chạy được trên máy local, cung cấp đầy đủ API để **phân tích link và tải nội dung** của cả 3 nền tảng. Phase này **chưa làm giao diện**: kiểm thử bằng `curl` và test tự động.

**Có trong Phase 1**

- `POST /api/resolve`, `GET /dl/{token}` (thường + HD ghép), `GET /zip/{token}`, ~~`GET /thumb/{token}` (dự phòng, mặc định tắt)~~ *(dời lại: chỉ làm khi một CDN chặn nhúng ảnh — system-design §6)*, `/healthz`, `/readyz` *(làm ở M9)*
- Nhận diện, chuẩn hoá và mở link rút gọn; router yt-dlp / gallery-dl
- Token mã hoá, cache + gộp request trùng, rate limit, giới hạn dung lượng / số stream
- Test offline (không cần mạng) + bộ test "live" chạy tay với 6 link mẫu

**Không có (để phase sau)**

- Trang HTML, PWA, Web Share → Phase 2
- Trang pháp lý, SEO → Phase 3
- Docker, deploy, CI/CD, canary → Phase 4

## 2. Điều kiện hoàn thành

| # | Điều kiện | Cách kiểm chứng |
|---|---|---|
| E1 | `curl` tải được video thường, video HD, ảnh, mp3 và ZIP cho 6 link mẫu | `scripts/e2e-live.sh` báo 6/6 · ✅ M9 |
| E2 | File tải về hợp lệ | `ffprobe` đọc được video; ảnh mở được; ZIP giải nén được · ✅ M9 |
| E3 | Server không ghi file xuống đĩa | Chạy e2e trong khi theo dõi thư mục tạm / `strace -e trace=openat` không thấy file media · ✅ M9 |
| E4 | RAM ổn định với 20 lượt tải đồng thời | RSS của server < 150 MB (chưa tính tiến trình yt-dlp/ffmpeg) và không tăng dần qua 3 vòng · ✅ M9 |
| E5 | Tải tiếp được (`Range`) với định dạng thường | `curl -r 1000000-` trả 206 đúng phần còn lại · ✅ M6, M9 |
| E6 | Chống lạm dụng hoạt động | Test: URL ngoài whitelist → 400; vượt rate limit → 429; token sửa 1 byte → 400; token hết hạn → 410 · ✅ M8: `api_test`, `token`, `limits_test` |
| E7 | Chất lượng code | `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test` đều xanh · ✅ M9 |
| E8 | Có tài liệu tóm tắt | `docs/phases/phase-1-summary.md` · ✅ M9 |

## 3. Cấu trúc dự án

```
video-downloader/
├─ Cargo.toml
├─ .env.example                 # mọi biến cấu hình, có giá trị mẫu
├─ scripts/
│  ├─ dev-setup.sh              # tạo .venv/ với yt-dlp + gallery-dl bản ghim
│  ├─ e2e-live.sh               # chạy 6 link mẫu qua server thật
│  └─ load-test.sh              # 20 lượt tải đồng thời + đo RSS
├─ tools-versions.txt           # ghim phiên bản yt-dlp, gallery-dl (dùng lại ở Phase 4)
├─ src/
│  ├─ main.rs                   # khởi động, graceful shutdown
│  ├─ lib.rs                    # build_app(config) -> Router  (để test gọi trực tiếp)
│  ├─ config.rs
│  ├─ error.rs                  # AppError + mã lỗi (§14) -> JSON response
│  ├─ platform.rs               # nhận diện, chuẩn hoá, mở link rút gọn
│  ├─ model.rs                  # MediaInfo, MediaItem, Format, Source, Remote
│  ├─ extractor/
│  │  ├─ mod.rs                 # trait Extractor + Router
│  │  ├─ process.rs             # chạy subprocess: semaphore, timeout, kill
│  │  ├─ ytdlp.rs               # gọi + parse JSON yt-dlp
│  │  ├─ gallerydl.rs           # gọi + parse JSON gallery-dl
│  │  └─ select.rs              # chọn định dạng (§9)
│  ├─ token.rs
│  ├─ filename.rs               # tên file an toàn + Content-Disposition (thêm ở M4)
│  ├─ cache.rs
│  ├─ stream/
│  │  ├─ direct.rs              # proxy CDN -> client, chuyển tiếp Range
│  │  ├─ mux.rs                 # ffmpeg ghép HD -> stdout -> client
│  │  └─ zip.rs                 # ZIP store-mode dạng stream (tự viết)
│  ├─ limits.rs                 # rate limit, giới hạn stream / IP
│  └─ routes/ { api.rs, download.rs, health.rs }
└─ tests/
   ├─ fixtures/                 # JSON từ Phase 0 đã làm sạch (thay URL CDN bằng URL giả)
   ├─ select_test.rs            # chọn định dạng từ fixture
   ├─ api_test.rs               # resolve với FakeExtractor
   └─ download_test.rs          # /dl, /zip với CDN giả (wiremock)
```

**Thư viện** (phiên bản mới nhất lúc lập plan): `axum 0.8`, `tokio 1`, `reqwest 0.13` (rustls, stream), `tower-http 0.7`, `tower_governor 0.8`, `moka 0.12` (future), `chacha20poly1305 0.11`, `base64 0.23`, `serde`/`serde_json`, `thiserror 2`, `tracing` + `tracing-subscriber`, `url 2`, `async_zip 0.0.19`, `tokio-util 0.7`. Dev: `wiremock 0.6`.

## 4. Các bước (milestone)

Mỗi bước kết thúc ở trạng thái **build + test xanh** và là **1 commit**.

### M1 — Khung dự án
- `cargo init`, cấu trúc thư mục, `Config` đọc từ env (+ `.env.example`), `tracing` log JSON/pretty.
- `AppError` + bảng mã lỗi §14 → response `{ "error": { "code", "message" } }`.
- `/healthz`; graceful shutdown (Ctrl+C chờ các stream đang chạy tối đa 10s).
- `scripts/dev-setup.sh`: tạo `.venv/` ở gốc repo với yt-dlp, gallery-dl bản ghim trong `tools-versions.txt`.
- ✅ `curl localhost:8080/healthz` → 200; clippy sạch.

### M2 — Nhận diện & chuẩn hoá URL (`platform.rs`)
- Parse URL, whitelist host theo nền tảng (gồm subdomain `m.`, `www.`, `web.`).
- Bỏ tham số theo dõi (`igsh`, `lqvp`, `avpt`, `mibextid`, `is_from_webapp`, `sender_device`, `_r`, `_t`…). *Khi làm: dùng **danh sách giữ lại** thay vì danh sách bỏ — IG/TikTok bỏ hết query, FB chỉ giữ `v`, `story_fbid`, `id`, `fbid`; đưa host về một dạng (`www.…`), bỏ `#…` và `/` cuối → URL ổn định để làm khoá cache (M5).*
- Mở link rút gọn (`vt.`/`vm.tiktok.com`, `fb.watch`, `facebook.com/share/…`): tối đa 5 bước redirect, **mỗi bước phải nằm trong whitelist** (chống SSRF).
- Phân loại `UrlKind` (Video / Photo / Post / Unknown) để router chọn extractor.
- ✅ Unit test dạng bảng ≥ 25 ca: 6 link mẫu, link có tracking, link sai domain, `http://`, IP thô, `localhost`, redirect ra ngoài whitelist (dùng wiremock).

### M3 — Extractor (`extractor/`)
- `process.rs`: chạy subprocess bằng mảng tham số (không qua shell), semaphore, timeout → kill, giới hạn kích thước stdout (ví dụ 20 MB), thu stderr.
- `ytdlp.rs`: lệnh như §4 system-design (`--ignore-no-formats-error` cho Instagram); parse JSON → `MediaInfo`; **cookie TikTok bỏ dấu ngoặc kép**.
- `gallerydl.rs`: `-j`, parse các message loại 3 (file) → ảnh/mp3.
- `select.rs`: quy tắc §9 — progressive (`null` = chưa rõ), loại `download` TikTok, gộp trùng, nhãn HD/SD, tạo lựa chọn HD ghép (`Source::Muxed`), đánh dấu `compat`.
- `Router`: chọn extractor theo `UrlKind`, fallback FB post → gallery-dl; map stderr → mã lỗi (bảng §14).
- `FakeExtractor` cho test.
- Fixture: lấy JSON Phase 0, **thay mọi URL CDN bằng URL giả**, cắt bớt trường không dùng. *Khi làm: `python3 -I scripts/make-fixtures.py` tạo lại `tests/fixtures/` từ `spikes/phase0/out/verify/` (thay URL CDN, cookie, tên/tiêu đề; giữ cấu trúc). Thêm test live `tests/extractor_live_test.rs` (`--ignored`) chạy lệnh thật với 6 link mẫu.*
- ✅ Test chọn định dạng cho cả 6 fixture khớp bảng ở phase-0-summary §3; test map lỗi từ stderr mẫu.

### M4 — Token (`token.rs`)
- `{ v, source, filename, kind, exp }` → serialize → XChaCha20-Poly1305 → base64url; khoá chính + khoá cũ.
- Lọc tên file an toàn (ASCII cho `filename`, UTF-8 percent-encode cho `filename*`).
- ✅ Test: mã hoá/giải mã, sửa 1 byte → lỗi, hết hạn → `TOKEN_EXPIRED`, giải được bằng khoá cũ, độ dài token thực tế với payload TikTok (ghi lại số đo).

### M5 — `/api/resolve` + cache
- Handler: validate → chuẩn hoá → cache (`moka::future::Cache`, TTL 10 phút; `get_with` tự gộp các request trùng đang chạy) → extractor → tạo token cho từng format, `zip_url` khi ≥ 2 item.
- Response đúng schema §6.
- ✅ Test với `FakeExtractor`: schema, cache hit không gọi extractor lần 2, 10 request đồng thời cùng URL → extractor chạy 1 lần.

### M6 — `/dl/{token}`
- **Direct**: `reqwest` stream từ CDN với header trong token, chuyển tiếp `Range` / `Content-Range` / `Content-Length` / `Accept-Ranges`, đặt `Content-Disposition`, `Content-Type`. Lỗi CDN 403/404 → `UPSTREAM_BLOCKED` / `NOT_FOUND`.
- **Muxed**: `ffmpeg -headers … -i <video> -i <audio> -map 0:v -map 1:a -c copy -movflags frag_keyframe+empty_moov -f mp4 pipe:1`; stream stdout; **kill ffmpeg khi client ngắt** (`kill_on_drop`); semaphore `FFMPEG_MAX_CONCURRENCY`.
- ✅ Test với wiremock: header đúng, 206 khi có Range, token sai/hết hạn, CDN trả 403. Test mux dùng 2 file mẫu nhỏ do ffmpeg tự tạo (`testsrc` + `sine`) phục vụ qua wiremock.
- *Khi làm thêm: danh sách CDN được phép, mã lỗi `BUSY`, giới hạn dung lượng khi stream (kể cả tổng trong `Content-Range`), cắt kết nối khi hỏng giữa chừng, test kill ffmpeg khi client ngắt (trước byte đầu và giữa chừng); cache kết quả mở link rút gọn 24h (`ShortLinkCache`). Đã chạy thử với CDN thật (system-design §6). E5 (`Range` → 206) đạt.*

### M7 — `/zip/{token}`
- `async_zip` chế độ store, ghi thẳng vào response body; tải tuần tự từng file từ CDN; đặt tên `01.jpg`, …, `audio.mp3`; giới hạn `MAX_ZIP_MB` (dừng và báo lỗi trong luồng nếu vượt).
- Video trong ZIP dùng bản h264 mặc định (không ghép HD trong ZIP).
- *Khi làm: tự viết bộ ghi ZIP thay vì `async_zip` (system-design §6), dạng deflate "khối không nén" để Java `ZipInputStream` (Android) đọc được; lỗi giữa chừng cắt kết nối; đã thử ZIP thật TikTok 30 file + IG 6 ảnh: `unzip -t` và `ZipInputStream` OK.*
- ✅ Test: ZIP 3 file giả → giải nén bằng crate `zip`/lệnh `unzip -t` OK; một file lỗi giữa chừng → kết thúc luồng có kiểm soát.

### M8 — Giới hạn & chống lạm dụng (`limits.rs`)
- `tower_governor`: `/api/resolve` 10 req/phút/IP (burst 5); `/dl`, `/zip`: tối đa `MAX_STREAMS_PER_IP` stream đồng thời.
- IP client: chỉ đọc `X-Forwarded-For` khi request đến từ `TRUSTED_PROXIES`, ngược lại dùng IP socket.
- Timeout tổng cho request resolve; giới hạn body request (1 KB).
- ✅ Test: 429 + `Retry-After`; stream thứ 4 cùng IP bị từ chối; XFF giả từ IP không tin cậy bị bỏ qua.
- *Khi làm: dùng thẳng crate `governor` thay `tower_governor` (cần lỗi JSON + logic IP riêng); client = IPv4 hoặc mạng IPv6 /64; XFF đọc từ phải sang trái; body ≤ 4 KB (khớp `MAX_INPUT_LEN` 2048 của M2) thay vì 1 KB; mã lỗi mới `TOO_MANY_DOWNLOADS`; thêm `RATE_LIMIT_RESOLVE_BURST`, `RESOLVE_TIMEOUT_SECS`.*

### M9 — Kiểm thử thật & đo đạc
- `scripts/e2e-live.sh`: với mỗi link mẫu → resolve → tải từng lựa chọn → `ffprobe` / kiểm tra ảnh / `unzip -t` → in bảng kết quả.
- `scripts/load-test.sh`: 20 lượt `/dl` đồng thời (file ~80 MB của FB reel HD), đo RSS 3 vòng.
- Kiểm tra E3 (không ghi đĩa).
- Viết `docs/phases/phase-1-summary.md`, cập nhật system-design nếu có thay đổi.
- ✅ Đạt E1–E8.
- *Khi làm: thêm `/readyz` (task nền kiểm tra yt-dlp/gallery-dl/ffmpeg mỗi 60 s, handler chỉ đọc kết quả); hai script tự chạy server release riêng với giới hạn nâng tạm (mọi request đến từ 127.0.0.1), không in token; E3 bằng `E2E_WRAP="strace -f …"`; e2e phát hiện FB thỉnh thoảng trả yt-dlp "only available for registered users" cho bài công khai → sửa phân loại lỗi + cho fallback gallery-dl. Số đo ở [phase-1-summary.md](phase-1-summary.md).*

## 5. Chiến lược test

| Loại | Chạy khi | Cần mạng? |
|---|---|---|
| Unit (`platform`, `select`, `token`, map lỗi) | `cargo test` | Không |
| Integration (API + CDN giả bằng wiremock, FakeExtractor) | `cargo test` | Không |
| Live (6 link mẫu, yt-dlp thật) | `cargo test -- --ignored` hoặc `scripts/e2e-live.sh` | Có |

Test offline không phụ thuộc Instagram/TikTok → luôn ổn định; bộ live dùng để phát hiện nền tảng đổi API (sau này thành canary ở Phase 4).

## 6. Rủi ro trong Phase 1

| Rủi ro | Giảm thiểu |
|---|---|
| ~~Token quá dài (cookie + URL TikTok ~1–3 KB)~~ | ✅ Đã xử lý ở M4: ZIP 29 ảnh không nén ~14,8 KB → **luôn nén deflate**; token thật dài nhất 2 855 ký tự (system-design §8) |
| Link mẫu hết hạn / bị xoá khi chạy live | Thay link khác cùng loại; bộ offline vẫn xanh |
| ~~`async_zip` khó dùng ở chế độ stream~~ | ✅ M7 dùng phương án dự phòng: tự ghi ZIP không nén (`src/stream/zip.rs`) |
| Nền tảng đổi API giữa chừng | Cập nhật yt-dlp/gallery-dl qua `tools-versions.txt` + `dev-setup.sh` |

## 7. Cần chốt trước khi bắt đầu

1. **Cách làm để học Rust** — chọn một:
   - **(A) Đề xuất:** tôi viết từng milestone, cuối mỗi milestone giải thích ngắn các khái niệm Rust chính (ownership, async, trait, error handling…) trong code đó; bạn đọc/hỏi rồi mới sang milestone tiếp.
   - (B) Tôi viết toàn bộ Phase 1, giải thích một lần trong bản tóm tắt.
   - (C) Bạn tự viết, tôi hướng dẫn và review.
2. **Môi trường dev**: yt-dlp/gallery-dl trong `.venv/` ở gốc repo (đề xuất; Docker để Phase 4) — đồng ý?
3. **Branch**: làm Phase 1 trên branch `phase-1` rồi merge vào nhánh chính khi xong, hay commit thẳng `master`? (Repo đang có nhánh `master`; nếu muốn đặt tên nhánh chính là `main` thì đổi luôn lúc này.)
