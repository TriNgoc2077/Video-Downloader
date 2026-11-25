# Phase 1 — Backend lõi (Rust) · Tóm tắt

> Thời gian: 2026-11-23 → 2026-11-24 · Trạng thái: **Hoàn thành** (E1–E8 đạt, chạy local)
> Plan: [phase-1-plan.md](phase-1-plan.md) · Thiết kế: [system-design.md](../system-design.md) v0.3 · Ghi chú học Rust: [learn-rust/phase-1/](../learn-rust/phase-1/)
> Công cụ: yt-dlp 2026.10.26, gallery-dl 1.32.21, ffmpeg 8.0.1 (`tools-versions.txt`)

## 1. Mục tiêu

Một server Rust chạy được trên máy local, cung cấp đầy đủ API để **phân tích link và tải nội dung** của Instagram, Facebook, TikTok. Chưa có giao diện: kiểm thử bằng `curl`, test tự động và script chạy với nền tảng thật.

## 2. Kết quả theo điều kiện hoàn thành

| # | Điều kiện | Đạt? | Bằng chứng |
|---|---|---|---|
| E1 | `curl` tải được video thường, video HD, ảnh, mp3 và ZIP cho 6 link mẫu | ✅ | `scripts/e2e-live.sh`: **6/6 link**, 5/5 nhóm (video, video HD ghép, ảnh, mp3, ZIP) — bảng ở §2.1 |
| E2 | File tải về hợp lệ | ✅ | Mọi video: `ffprobe` thấy luồng hình + tiếng; 36 ảnh + 1 mp3 đọc được bằng `ffprobe`; 2 ZIP qua `unzip -t` **và** Java `ZipInputStream` (đọc tuần tự kiểu Android) |
| E3 | Server không ghi file xuống đĩa | ✅ | Toàn bộ lượt e2e chạy dưới `strace -f` (server + mọi tiến trình con): **không một lần mở file để ghi** ngoài `/dev/null` — kể cả yt-dlp (`--no-cache-dir`), gallery-dl, ffmpeg (§2.2) |
| E4 | RAM ổn định với 20 lượt tải đồng thời | ✅ | `scripts/load-test.sh`, file FB 83 MB, 20 × 3 vòng: RSS đỉnh **15,2 / 15,6 / 15,9 MB**; client chậm 1 MB/s: **34,9 / 37,8 / 35,4 MB** — xa mức 150 MB, không tăng dần (§2.3) |
| E5 | Tải tiếp được (`Range`) | ✅ | `curl -r 1000000-` → **206**, đúng phần còn lại (so từng byte bằng `cmp`) cho TikTok, IG, FB |
| E6 | Chống lạm dụng | ✅ | `api_test` (URL ngoài whitelist → 400), `limits_test` (429 + `Retry-After`, lượt tải thứ 4 → 429), unit test `token` (sửa 1 byte → 400, hết hạn → 410) |
| E7 | Chất lượng code | ✅ | `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` sạch; `cargo test`: **142 test qua**, 8 test bỏ qua mặc định (`--ignored`: 7 test live + 1 đo độ dài token) |
| E8 | Có tài liệu tóm tắt | ✅ | File này |

### 2.1 Kết quả e2e (2026-11-24, máy local, IP dân dụng VN)

| Link mẫu | Phân tích | Tải về |
|---|---|---|
| TikTok video | 1,7 s | 540p h264 2,5 MB · 1080p 1,5 MB · `Range` 206 |
| TikTok slideshow (`vt.tiktok.com`) | 1,5 s | 29 ảnh + 1 mp3 · ZIP 30 file 1,8 MB trong 2,0 s |
| IG reel | 2,4 s | HD 2,0 MB · **1080p ghép** 3,4 MB (0,5 s) · `Range` 206 |
| IG carousel | 2,5 s | 6 ảnh gốc · ZIP 6 file 1,8 MB |
| FB reel | 2,1 s | HD 83 MB (3,1 s) · SD 17 MB · **1440p ghép** 211 MB (8,6 s) · `Range` 206 |
| FB bài ảnh | 4,0 s | 1 ảnh 262 KB (yt-dlp thất bại → gallery-dl, nên chậm hơn) |

Các script tự chạy một server release riêng với **giới hạn nâng tạm** (vì mọi request đến từ 127.0.0.1): `RATE_LIMIT_RESOLVE_PER_MIN=1000`, `RATE_LIMIT_RESOLVE_BURST=1000`, `MAX_STREAMS_PER_IP=100` (e2e) / `1000` (load test). Giá trị mặc định không đổi.

### 2.2 E3 — cách đo

`E2E_WRAP="strace -f -qq -o trace.txt -e trace=openat,open,creat,rename*,unlink*,mkdir*,execve" scripts/e2e-live.sh` → lọc mọi lời gọi có `O_WRONLY`/`O_RDWR`/`O_CREAT`, `rename`, `unlink`, `mkdir` thành công, nhóm theo chương trình. Kết quả: chỉ có `/dev/null` (stdin/stderr của tiến trình con). File tạm nào cũng không có — dữ liệu media chỉ đi qua bộ nhớ.

### 2.3 E4 — cách đo

Resolve 1 lần, lấy định dạng mặc định (HD 83 MB, tải thẳng từ CDN — kiểm tra bằng `Range: bytes=0-0` → 206), chạy 20 `curl` cùng lúc, 3 vòng. Đọc `VmRSS` trong `/proc/<pid>/status` mỗi 0,5 s, lấy đỉnh từng vòng (không dùng `VmHWM` vì nó giữ đỉnh của cả quá trình). Ghi giờ bắt đầu/kết thúc từng client: cả 20 cùng chạy suốt mỗi vòng.

| Chế độ | Vòng 1 | Vòng 2 | Vòng 3 | Nghỉ sau cùng | Thời gian/vòng |
|---|---|---|---|---|---|
| Client đọc hết tốc độ (~25 MB/s tổng) | 15,2 MB | 15,6 MB | 15,9 MB | 15,4 MB | 67 s |
| Client giới hạn 1 MB/s (CDN nhanh hơn client) | 34,9 MB | 37,8 MB | 35,4 MB | 30,3 MB | 83 s |

Lúc nghỉ trước khi tải: ~12 MB. Lượt chậm cho thấy cơ chế "chờ client" (backpressure) hoạt động: server chỉ giữ một lượng dữ liệu có giới hạn cho mỗi lượt tải chứ không đọc hết file vào RAM. Chưa tính yt-dlp (~70 MB mỗi lượt phân tích) và ffmpeg.

## 3. Đã làm

| Milestone | Commit | Nội dung |
|---|---|---|
| M1 | `c2d2ab6` | Khung dự án, `Config` từ env, `AppError` + mã lỗi §14, `/healthz`, tắt êm (graceful shutdown), `dev-setup.sh` |
| M2 | `1ebac6c` | Nhận diện + chuẩn hoá URL (danh sách giữ tham số), mở link rút gọn từng bước có kiểm tra whitelist (chống SSRF) |
| M3 | `4ba61e5` | Chạy tiến trình con an toàn, yt-dlp + gallery-dl, chọn định dạng §9, router + fallback, phân loại lỗi từ stderr |
| M4 | `1ad043a` | Token XChaCha20-Poly1305 (nén deflate, khoá chính + khoá cũ), tên file an toàn + `Content-Disposition` |
| M5 | `c4c09ff` | `POST /api/resolve`, cache 10 phút gộp request trùng, cache link rút gọn 24h |
| M6 | `370fe14` | `GET /dl/{token}`: stream thẳng (chuyển tiếp `Range`), ghép HD bằng ffmpeg, danh sách CDN, cắt kết nối khi hỏng giữa chừng |
| M7 | `45edae4` | `GET /zip/{token}`: bộ ghi ZIP stream tự viết, đọc được bằng Java `ZipInputStream` |
| M8 | `881a4b9` | Rate limit, tối đa 3 lượt tải cùng lúc mỗi client, IP thật qua proxy tin cậy |
| M9 | (commit này) | `/readyz`, `scripts/e2e-live.sh`, `scripts/load-test.sh`, đo E1–E4, sửa lỗi FB "đòi đăng nhập" |

Quy mô: ~6 400 dòng Rust trong `src/`, ~2 500 dòng test trong `tests/`; 9 bài ghi chú học Rust.

## 4. Phát hiện / bài học

1. **Facebook thất thường với yt-dlp** (M9): với cùng bài ảnh công khai, yt-dlp **2 lần trong khoảng 10 lượt** nhận `This video is only available for registered users`. Các lượt còn lại (kể cả vài giây sau) nhận `Cannot parse data`, rồi gallery-dl lấy được ảnh. Câu "registered users" trước đó không được nhận ra → trả `500 INTERNAL`. Đã sửa (§5). Đường mới "đòi đăng nhập → thử gallery-dl" mới được kiểm bằng unit test: 5 lần chạy lại sau khi sửa đều không gặp lại lỗi này. Bài học: chỉ chạy e2e nhiều lần mới thấy lỗi kiểu này → canary Phase 4 phải ghi lại stderr của mọi lần trượt.
2. **TikTok chặn tạm IP** sau khoảng 5–6 lượt phân tích trong vài phút (`UPSTREAM_BLOCKED`, 403); lần chạy M9 bị chặn lúc 17:43, đến 17:56 đã tải lại được. Trên VM datacenter có thể còn chặt hơn → **[P0-VM]**, có thể cần `EXTRACT_PROXY_URL`.
3. **ffmpeg thoát mã 0 khi CDN cắt kết nối giữa chừng** (M6) → phải thêm `-xerror`, nếu không người dùng nhận file thiếu mà không biết. Thêm `-rw_timeout` cho CDN "im lặng".
4. **Java `ZipInputStream` (nhiều app Android) từ chối file "stored" có data descriptor** (M7) → dùng deflate gồm toàn khối không nén.
5. **So mã lỗi HTTP bằng số trần là sai**: ID bài viết chứa "403" (M3) → luôn so kèm chữ (`error 403`).
6. **yt-dlp không nhận `m.tiktok.com/@user/video/…`** (M5) → chỉ giữ `m.` cho dạng `/v/`.
7. **Token**: dài 1,1–2,9 KB với link thật, 8,7 KB trường hợp xấu nhất (ZIP 30 file) — vẫn dưới giới hạn URL của trình duyệt/proxy (M4).
8. **RAM không phải nút thắt**: 20 lượt tải chỉ tốn 15–38 MB; giới hạn thật là băng thông, yt-dlp (~70 MB/lượt) và ffmpeg.
9. Kỹ thuật kiểm thử: `strace -o FILE PROG` **bỏ qua SIGTERM** → script phải dừng chính server (con của strace) chứ không dừng strace.

## 5. Quyết định mới hoặc thay đổi

| Quyết định | Lý do | Đã cập nhật tài liệu? |
|---|---|---|
| Danh sách **giữ lại** tham số URL thay vì danh sách bỏ (M2) | Không phải đuổi theo tham số theo dõi mới | ✅ plan M2, system-design §4 |
| Router: FB bài viết yt-dlp → gallery-dl; cả hai lỗi → `NOT_FOUND` (M3) | FB trả 500 cho bài không tồn tại | ✅ §14 |
| Token luôn nén deflate trước khi mã hoá (M4) | ZIP 29 ảnh không nén ~14,8 KB | ✅ §8 |
| Trả `410` cho token thật nhưng không đọc được sau khi giải mã (M5) | Giao diện tự resolve lại | ✅ §8 |
| Danh sách CDN được phép, mã `BUSY`, cắt kết nối khi hỏng giữa chừng (M6) | Chống biến thành proxy mở; không bao giờ ra file thiếu | ✅ §6, §13 |
| Tự viết bộ ghi ZIP thay `async_zip` (M7) | Stream thật + tương thích Android | ✅ §6 |
| `governor` thay `tower_governor`; client = IPv4 hoặc IPv6 /64; body 4 KB; `TOO_MANY_DOWNLOADS` (M8) | Lỗi JSON + logic IP riêng | ✅ §13, §14 |
| **`/readyz` kiểm tra công cụ bằng task nền mỗi 60 s** (M9) | Không cho request bắt server sinh tiến trình; readiness không "nhấp nháy" khi tải nặng | ✅ §6 |
| **yt-dlp "cần đăng nhập" ở tuyến có fallback → thử gallery-dl** (M9); câu `registered users` → `PRIVATE_OR_LOGIN_REQUIRED` | Phát hiện 1 ở §4. Đánh đổi: bài FB private tốn thêm 1 lượt gallery-dl (~2 s) trước khi báo lỗi | ✅ §4, §14 |
| **Dời `/thumb/{token}`** ra khỏi Phase 1 (M9) | ADR-9: chỉ là dự phòng, mặc định tắt; không điều kiện nào cần nó | ✅ §6, plan |

## 6. Việc còn tồn đọng

- `/thumb/{token}` — làm khi một CDN đổi CORP / chặn nhúng ảnh.
- ZIP: tải trước file kế tiếp khi đang gửi file hiện tại (ZIP TikTok 30 ảnh hiện 2–6,6 s, tải tuần tự).
- `HEAD` vào `/dl` (HD) và `/zip` khởi động công việc rồi huỷ — tốn tài nguyên vô ích; cân nhắc trả lời `HEAD` riêng.
- Kẽ hở chấp nhận (system-design §13): ffmpeg tự theo redirect không qua danh sách CDN; URL ký số + cookie thấy được qua `ps` trong máy chủ.
- **[P0-VM]**: toàn bộ e2e + phát hiện 2 cần chạy lại trên IP datacenter (đầu Phase 4); link `facebook.com/share/…` cần thêm mẫu.
- Rate limit theo IP có thể chặn nhầm người dùng di động sau CGNAT → chỉnh khi có lưu lượng thật.
- Chưa thử trên điện thoại: video ghép HD không có `Content-Length` (không hiện % tải), mở ZIP trên Android/iOS → Phase 2.
- Bộ test live (`--ignored`) không chạy lại ở M9 (e2e đã bao trùm và tiết kiệm lượt TikTok).

## 7. Đầu vào cho phase tiếp theo (Phase 2 — giao diện)

- **API** đã ổn định: schema `/api/resolve` ở system-design §6, mã lỗi + câu thông báo tiếng Việt ở §14 (lấy `error.message` hiển thị thẳng).
- `expires_in` = 3600 s; `/dl` / `/zip` trả **`410 TOKEN_EXPIRED`** → giao diện gọi lại `/api/resolve` (cache 10 phút nên nhanh).
- `429 RATE_LIMITED` và `429 TOO_MANY_DOWNLOADS` có `Retry-After` → hiện thời gian chờ. **"Lưu cả loạt"** (tải từng file thành Blob) phải chạy **tối đa 3 file cùng lúc** (`MAX_STREAMS_PER_IP`) — tuần tự là an toàn nhất.
- Lựa chọn HD ghép (`compat: "limited"`, VP9/AV1) có thể không xem được trên iPhone đời cũ → cảnh báo nhỏ; không có `Content-Length` → thanh tiến trình không biết %.
- `zip_url` chỉ có khi bài từ 2 file trở lên. `thumbnail_url` là URL CDN trực tiếp → `<img referrerpolicy="no-referrer">`.
- `/readyz` sẵn cho healthcheck Docker ở Phase 4; `TOKEN_KEY` và `TRUSTED_PROXIES` (địa chỉ Caddy) bắt buộc đặt khi deploy.
