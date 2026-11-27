# Phase 0 — Kiểm tra tính khả thi · Tóm tắt

> Thời gian: 2026-11-23 → 2026-11-23, bổ sung VM AWS 2026-11-27 (Phase 4 M22) · Trạng thái: **Hoàn thành (local + VM AWS)**; VM Oracle chạy lại khi có tài khoản
> Công cụ: yt-dlp 2026.10.26, gallery-dl 1.32.21, ffmpeg 8.0.1 · Script: [`spikes/phase0/`](../../spikes/phase0/)

## 1. Mục tiêu

Xác nhận yt-dlp (và công cụ bổ sung nếu cần) lấy được nội dung công khai IG/FB/TikTok không cần đăng nhập; ghi lại định dạng, yêu cầu header/cookie, hành vi CDN, để chốt thiết kế Phase 1.

## 2. Kết quả theo điều kiện hoàn thành

| Điều kiện | Đạt? | Ghi chú |
|---|---|---|
| Bảng kết quả 3 nền tảng — **local** (IP dân dụng VN) | ✅ | Mục 3 |
| Bảng kết quả 3 nền tảng — **VM AWS** (IP datacenter, Singapore) | ✅ | Mục 3.6 (2026-11-27) |
| Bảng kết quả 3 nền tảng — **VM Oracle** (IP datacenter) | ⏳ | Chưa có tài khoản Oracle; chạy lại bằng cùng lệnh khi có (IP Oracle có uy tín khác IP AWS) |
| Kết luận đi tiếp / cần proxy / server nhà | ✅ | **Đi tiếp trên IP datacenter**, không cần proxy cho 5/6 loại bài. Riêng **bài ảnh Facebook** bị đòi đăng nhập trên AWS (mục 3.6) |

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

### 3.6 Trên VM AWS (2026-11-27, Phase 4 M22)

EC2 `t4g.small` (arm64, Ubuntu 24.04), vùng `ap-southeast-1` (Singapore). Công cụ đúng bản ghim trong `tools-versions.txt` (yt-dlp 2026.10.26, gallery-dl 1.32.21, curl_cffi 0.17.0; cả ba có bản arm64). Lệnh: `extract.py --label aws` + `analyze.py --label aws`, sau đó **lặp lại mỗi mẫu 3 lần** cách nhau vài giây. Cùng ngày chạy lại ở máy nhà (`--label local-m22`) để so.

| Mẫu | AWS (3 lần lặp) | Máy nhà cùng ngày | Ghi chú |
|---|---|---|---|
| TikTok video | ✅ 3/3 (14 định dạng) | ⚠️ lần đầu `403` ở bước tải trang, chạy lại thì được | IP nhà cũng không ổn định với TikTok |
| TikTok ảnh | ✅ 3/3 gallery-dl, 30 file (29 ảnh + mp3) | ✅ | Lặp với link đã mở (`vt.tiktok.com` → `tiktok.com/@…/photo/…`) |
| IG reel | ✅ 3/3 (12 định dạng) | ✅ | |
| IG bài ảnh | ✅ 3/3 (6 ảnh, `--ignore-no-formats-error`) | ✅ | |
| FB reel | ✅ 3/3 (11 định dạng) | ✅ | |
| FB bài ảnh | ❌ **3/3 `AuthRequired`** ("You must be logged in to continue viewing images") | ✅ 1 ảnh | yt-dlp vẫn `Cannot parse data` như ở local; gallery-dl (đường dự phòng) bị đòi đăng nhập **chỉ trên IP datacenter** |

Thời gian một lượt trên AWS: 1,2–2,2 s (máy nhà 1,6–3,5 s).

**URL CDN có gắn IP không** (phân tích trên VM, tải 1 KB đầu **từ máy nhà**):

| Mẫu | Từ máy nhà, không header | Kết luận |
|---|---|---|
| FB reel (`video-sin2-3.xx.fbcdn.net`) | ✅ 206 | Không gắn IP |
| IG reel (`scontent-sin6-1.cdninstagram.com`) | ✅ 206 | Không gắn IP |
| IG ảnh | ✅ 206 | Không gắn IP |
| TikTok ảnh (`p16-common-sign.tiktokcdn.com`) | ✅ 206 | Không gắn IP |
| TikTok video (`v16-webapp-prime.tiktok.com`) | ❌ 403 nếu chỉ có header · ✅ **206** khi gửi `Referer` + cookie `tt_chain_token` (đã bỏ ngoặc kép) mà VM nhận được | Không gắn IP, nhưng gắn với **cookie** của lượt trích xuất |

Hệ quả:
- Phương án **tải thẳng từ CDN** cho IG / FB (system-design §17) **khả thi**: trình duyệt tải được URL mà server lấy ra. TikTok video **vẫn phải stream qua server**: URL không gắn IP, nhưng cần cookie + `Referer` mà trình duyệt không gửi được sang tên miền khác, và CORS chỉ cho `tiktok.com`.
- URL CDN lấy trên VM trỏ tới điểm CDN **ở Singapore** (`sin`), không phải ở Việt Nam (`fsgn`, `fhan` như ở máy nhà). Nếu tải thẳng từ CDN, người dùng ở Việt Nam sẽ tải từ Singapore.
- Bài ảnh Facebook: trên host datacenter, người dùng sẽ thấy lỗi "riêng tư / cần đăng nhập" (`PRIVATE_OR_LOGIN_REQUIRED`) dù bài công khai. Cách xử lý chờ bạn quyết định (phase-4-plan, "Khi làm (M22)").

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
- [x] Chạy lại trên **VM AWS** (`--label aws`, 2026-11-27): mục 3.6.
- [ ] Chạy lại trên **VM Oracle** (`--label oracle`) khi có tài khoản: IP Oracle có thể bị đối xử khác IP AWS.
- [x] Trên VM: trích xuất ở VM, tải URL CDN từ máy nhà → **không URL nào gắn IP**; TikTok video cần cookie của lượt trích xuất (mục 3.6).
- [ ] ~~Thêm mẫu (FB bài có video, IG trộn ảnh + video, IG story, `facebook.com/share/...`)~~ — không làm; xử lý khi gặp lỗi thực tế (D15).

## 7. Đầu vào cho Phase 1

- Hai extractor sau `Extractor` trait: `YtDlp`, `GalleryDl`; router theo URL đã mở link rút gọn.
- MVP: progressive (IG/FB 720p, TikTok 1080p h265 + 540p h264), **HD ghép bằng ffmpeg** (IG 1080p, FB 1440p), ảnh, mp3; stream qua server với `Range` (trừ HD ghép).
- `/zip/{token}` cho "Tải tất cả"; phía giao diện (Phase 2) thêm lưu cả loạt qua Web Share.
- Token mang theo `Referer` + cookie đã bỏ ngoặc kép (TikTok); token HD chứa 2 nguồn (hình + tiếng).
