# Phase 0 — Kiểm tra tính khả thi · Tóm tắt

> Thời gian: 2026-11-23 → 2026-11-23 · Trạng thái: **Hoàn thành (local)** — phần VM Oracle dời sang đầu Phase 4
> Công cụ: yt-dlp 2026.10.26, gallery-dl 1.32.21, ffmpeg 8.0.1 · Script: [`spikes/phase0/`](../../spikes/phase0/)

## 1. Mục tiêu

Xác nhận yt-dlp (và công cụ bổ sung nếu cần) lấy được nội dung công khai IG/FB/TikTok không cần đăng nhập; ghi lại định dạng, yêu cầu header/cookie, hành vi CDN, để chốt thiết kế Phase 1.

## 2. Kết quả theo điều kiện hoàn thành

| Điều kiện | Đạt? | Ghi chú |
|---|---|---|
| Bảng kết quả 3 nền tảng — **local** (IP dân dụng VN) | ✅ | Mục 3 |
| Bảng kết quả 3 nền tảng — **VM Oracle** (IP datacenter) | ⏳ | Chưa có tài khoản Oracle |
| Kết luận đi tiếp / cần proxy / server nhà | ✅ một phần | **Đi tiếp** với local; kết luận về IP datacenter chờ VM |

## 3. Kết quả chi tiết (local)

### 3.1 Trích xuất

| Mẫu | yt-dlp | gallery-dl | Thời gian | Nội dung lấy được |
|---|---|---|---|---|
| TikTok video | ✅ | – | 2,4s | mp4 progressive: h264 540p, h265 tới 1080p |
| TikTok ảnh (slideshow, link `vt.tiktok.com`) | ❌ `Unsupported URL` (`/photo/`) | ✅ | 2,2s | 29 ảnh jpeg + 1 mp3 nhạc nền |
| IG reel | ✅ | – | 2,4–3,0s | progressive h264 720p + DASH VP9 tới 1080p |
| IG bài ảnh (carousel) | ❌ `No video formats found` → ✅ với `--ignore-no-formats-error` | ❌ 401 (cần đăng nhập) | 3,3s | 6 ảnh, bản gốc 941×1672 |
| FB reel | ✅ | – | 2,6s | progressive h264 `sd` 360p / `hd` 720p + DASH AV1 tới 1440p |
| FB bài viết (ảnh) | ❌ `Cannot parse data` | ✅ | 3,1s | 1 ảnh png (đã xác nhận: bài có đúng 1 ảnh) |

5 lần trích xuất IG liên tiếp từ cùng IP: không bị chặn, 2,4–2,9s mỗi lần.

### 3.2 Định dạng video

- **IG**: format `1/2/3` và **FB**: `sd/hd` có `vcodec/acodec = null` trong JSON nhưng ffprobe xác nhận là **h264 + aac đã gộp sẵn** → coi `null` là "chưa rõ" chứ không phải "không có".
- Bản progressive tốt nhất: **IG 720p, FB 720p, TikTok 1080p (h265) / 540p (h264)**.
- Chất lượng cao hơn (IG 1080p VP9, FB 1440p AV1) chỉ có dạng **tách hình/tiếng** → cần ffmpeg ghép.
- Thử ghép IG 1080p bằng `ffmpeg -c copy -movflags frag_keyframe+empty_moov -f mp4 pipe:1`: **0,4s, ~66 MB RAM**, file chạy được. Lưu ý tương thích: VP9/AV1 trong mp4 có thể không xem được trên iPhone đời cũ / app Ảnh.
- TikTok format `download` là bản **có watermark** → loại.
- Format progressive của IG/FB **không có `height`** trong JSON → không sắp xếp theo độ phân giải được; FB dựa vào `format_id` (`hd` > `sd`), IG chỉ có 1 bản (3 format trùng nhau).

### 3.3 Hành vi CDN

| | IG / FB CDN (`*.fbcdn.net`) | TikTok CDN (`*.tiktok.com`, `*.tiktokcdn.com`) |
|---|---|---|
| Tải không cần header | ✅ 206 | ❌ 403 (video) · ✅ (ảnh) |
| Header bắt buộc | Không | **`Referer: https://www.tiktok.com/...` + cookie `tt_chain_token`** |
| `Range` / tải tiếp | ✅ | ✅ |
| `Access-Control-Allow-Origin` | `*` | `https://www.tiktok.com` (video) · `*` (ảnh) |
| `Cross-Origin-Resource-Policy` | `cross-origin` | không đặt |
| Thời hạn URL | `oe=` ≈ +35h … +107h (dao động) | `expire=` / `x-expires=` ≈ +48h |
| `Content-Disposition` | không có | không có |

### 3.4 Tài nguyên

- Khởi động yt-dlp: 0,47s, ~50 MB. Một lượt trích xuất: ~68 MB RAM peak.
- gallery-dl: ~46–52 MB.

### 3.5 Kiểm chứng lại

Sau khi gộp các bước vào script, chạy lại toàn bộ (`extract.py` → `analyze.py`, nhãn `verify`): **6/6 mẫu lấy được nội dung, 6/6 URL CDN tải thử thành công (206)** — gồm TikTok video sau khi bỏ dấu ngoặc ở cookie.

## 4. Phát hiện / bài học

1. **yt-dlp chỉ chuyên video** — bài ảnh TikTok và FB cần **gallery-dl**; ảnh IG lấy được từ yt-dlp với `--ignore-no-formats-error` (danh sách `thumbnails`, phần tử cuối là ảnh gốc). gallery-dl không dùng được cho IG (401).
2. **Bẫy cookie TikTok**: trường `cookies` của yt-dlp chứa `tt_chain_token="…"` (có dấu ngoặc kép). Gửi nguyên văn → 403; phải **bỏ dấu ngoặc** → 200. Ghi lại để parse đúng trong Rust.
3. **Không cần proxy thumbnail** — cả ba CDN cho phép nhúng ảnh từ domain khác. Chỉ cần `referrerpolicy="no-referrer"` cho chắc.
4. **IG/FB CDN có CORS `*`** → về lý thuyết trình duyệt có thể tải trực tiếp từ CDN (không tốn băng thông server). Chưa biết URL có bị gắn với IP người trích xuất không → kiểm tra trên VM.
5. **Link rút gọn** (`vt.tiktok.com`) phải được mở ra (follow redirect) trước, vì URL thật quyết định dùng công cụ nào (`/video/` → yt-dlp, `/photo/` → gallery-dl).
6. Bài ảnh có thể rất nhiều file (TikTok: 29 ảnh) → tải từng ảnh trên điện thoại rất mệt → cần **"Tải tất cả" dạng ZIP**.

## 5. Quyết định mới hoặc thay đổi

| Quyết định | Lý do | Đã cập nhật tài liệu? |
|---|---|---|
| Thêm **gallery-dl** làm extractor thứ hai cho bài ảnh (TikTok, FB) | yt-dlp không hỗ trợ | ✅ system-design §4, §19 |
| Định tuyến extractor theo URL đã mở rộng + fallback | Mục 4.1, 4.5 | ✅ §4 |
| `/thumb` proxy → chỉ dự phòng, mặc định nhúng trực tiếp | Mục 4.3 | ✅ §6 |
| Token TTL 60 phút (thay vì 10) | URL CDN sống ≥ 48h | ✅ §8 |
| Quy tắc nhận diện progressive: `vcodec`/`acodec` là `null` = chưa rõ | Mục 3.2 | ✅ §9 |
| Loại format TikTok `download` (watermark) | Mục 3.2 | ✅ §9 |
| **HD ghép bằng ffmpeg có trong MVP** (mặc định vẫn h264) | Rẻ; chốt sau Phase 0 | ✅ PLAN D13, §9, ADR-10 |
| **"Tải tất cả": ZIP + lưu cả loạt** (Web Share vào Ảnh / tải lần lượt) | Người dùng cần cả hai | ✅ PLAN D14, §5.3, ADR-11 |
| Không thêm link mẫu; lỗi phát sinh khi dùng thật xử lý dần | Chốt sau Phase 0 | ✅ PLAN D15 |

## 6. Việc còn tồn đọng

- [x] Xác nhận số ảnh thực tế của bài FB mẫu: đúng 1 ảnh.
- [ ] **Chạy lại toàn bộ trên VM Oracle** (`python -I extract.py --label oracle` + `analyze.py --label oracle`) → kết luận về chặn IP datacenter. *Dời sang đầu Phase 4.*
- [ ] Trên VM: trích xuất ở VM, tải URL CDN từ máy nhà → kiểm tra URL IG/FB có gắn IP không (quyết định khả năng "tải trực tiếp từ CDN"). *Dời sang Phase 4.*
- [ ] ~~Thêm mẫu (FB bài có video, IG trộn ảnh + video, IG story, `facebook.com/share/...`)~~ — không làm; xử lý khi gặp lỗi thực tế (D15).

## 7. Đầu vào cho Phase 1

- Hai extractor sau `Extractor` trait: `YtDlp`, `GalleryDl`; router theo URL đã mở link rút gọn.
- MVP: progressive (IG/FB 720p, TikTok 1080p h265 + 540p h264), **HD ghép bằng ffmpeg** (IG 1080p, FB 1440p), ảnh, mp3; stream qua server với `Range` (trừ HD ghép).
- `/zip/{token}` cho "Tải tất cả"; phía giao diện (Phase 2) thêm lưu cả loạt qua Web Share.
- Token mang theo `Referer` + cookie đã bỏ ngoặc kép (TikTok); token HD chứa 2 nguồn (hình + tiếng).
