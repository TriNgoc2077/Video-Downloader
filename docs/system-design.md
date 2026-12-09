# Tài liệu thiết kế hệ thống

> Phiên bản: 0.5 (sau Phase 3) · Cập nhật: 2026-11-25
> Điểm đánh dấu **[P0-VM]** còn chờ kiểm tra trên VM Oracle. Kết quả Phase 0: [phase-0-summary.md](phases/phase-0-summary.md).

## Mục lục

1. [Tổng quan](#1-tổng-quan)
2. [Yêu cầu](#2-yêu-cầu)
3. [Kiến trúc tổng thể](#3-kiến-trúc-tổng-thể)
4. [Thành phần](#4-thành-phần)
5. [Luồng xử lý](#5-luồng-xử-lý)
6. [API](#6-api)
7. [Mô hình dữ liệu](#7-mô-hình-dữ-liệu)
8. [Token tải](#8-token-tải)
9. [Chọn định dạng](#9-chọn-định-dạng)
10. [Đa ngôn ngữ & định tuyến trang](#10-đa-ngôn-ngữ--định-tuyến-trang)
11. [PWA](#11-pwa)
12. [SEO](#12-seo)
13. [Bảo mật & chống lạm dụng](#13-bảo-mật--chống-lạm-dụng)
14. [Xử lý lỗi](#14-xử-lý-lỗi)
15. [Triển khai & cập nhật tự động](#15-triển-khai--cập-nhật-tự-động)
16. [Giám sát](#16-giám-sát)
17. [Scale](#17-scale)
18. [Rủi ro](#18-rủi-ro)
19. [Nhật ký quyết định](#19-nhật-ký-quyết-định)

---

## 1. Tổng quan

**PasteGo** — web công khai cho phép dán link Instagram / Facebook / TikTok và tải video/ảnh về thiết bị. Không đăng nhập, ưu tiên điện thoại, có PWA.

**Nguyên tắc thiết kế**

- **Không tự viết extractor** — dùng yt-dlp (video) và gallery-dl (bài ảnh), chỉ bọc lại.
- **Stateless** — server không lưu file, không database; mọi thông tin cần cho lượt tải nằm trong token mã hoá → dễ chạy nhiều instance.
- **Không phải proxy mở** — server chỉ stream những URL do chính nó vừa phân tích.
- **Nhẹ cho mobile** — HTML render sẵn, JS tối thiểu.

**Ngoài phạm vi (non-goals)**: tài khoản người dùng, lịch sử tải, nội dung private trên trang công khai, lưu trữ file, ứng dụng native.

## 2. Yêu cầu

### Chức năng

| ID | Yêu cầu |
|---|---|
| F1 | Dán link → nhận diện nền tảng → hiển thị preview (thumbnail, tiêu đề, tác giả, thời lượng) |
| F2 | Chọn chất lượng (gồm HD ghép bằng ffmpeg); tải video (mp4), ảnh (jpg/png) hoặc nhạc (mp3) |
| F3 | Bài nhiều media (IG carousel, TikTok slideshow): liệt kê từng item, tải từng cái, hoặc **"Tải tất cả"** dạng ZIP / lưu cả loạt (§5.3) |
| F4 | File tải về với tên dễ đọc, lưu thẳng về thiết bị |
| F5 | PWA: cài lên màn hình chính; Android nhận link qua "Chia sẻ" |
| F6 | Trang hướng dẫn cài PWA, FAQ, pháp lý (Điều khoản, Quyền riêng tư, Bản quyền/DMCA) |
| F7 | Tiếng Việt; tiếng Anh ở Phase 5 |

### Phi chức năng

| ID | Yêu cầu | Mục tiêu |
|---|---|---|
| N1 | Lưu lượng | 2–5k người/ngày; thiết kế để lên 20–50k/ngày |
| N2 | Độ trễ phân tích link | p50 < 3s, p95 < 8s (phụ thuộc nền tảng) |
| N3 | Hiệu năng trang | Lighthouse mobile ≥ 95, LCP < 2s trên 4G |
| N4 | Tài nguyên | Chạy thoải mái trên 1 VM ARM free (≤ 1 GB RAM cho app) |
| N5 | Bảo trì | Khi nền tảng đổi API: cập nhật tự động trong ≤ 24h nếu yt-dlp đã có bản vá |
| N6 | Quyền riêng tư | Không cookie theo dõi; log không lưu IP thô quá 7 ngày |

## 3. Kiến trúc tổng thể

```mermaid
flowchart LR
    U["Trình duyệt / PWA<br/>trên điện thoại"] -->|HTTPS| C["Caddy<br/>TLS, nén, HTTP/2"]
    C --> RL

    subgraph APP["Rust app (axum)"]
        RL[Rate limiter]
        P["Pages SSR<br/>askama + i18n"]
        R["POST /api/resolve"]
        D["GET /dl/:token"]
        T["GET /thumb/:token"]
        CA[("Cache<br/>moka, in-memory")]
        EX[Extractor trait]
        RL --> P & R & D & T
        R --> CA
        R --> EX
    end

    EX -->|subprocess, semaphore| Y[yt-dlp<br/>video, ảnh IG]
    EX -->|subprocess, semaphore| G[gallery-dl<br/>ảnh TikTok, FB]
    Y -->|API/HTML| PL[Instagram / Facebook / TikTok]
    G -->|API/HTML| PL
    D -->|stream| CDN[CDN của nền tảng]
    T -.->|dự phòng| CDN
    U -.->|thumbnail nhúng trực tiếp| CDN
```

Một container Docker gồm: binary Rust + yt-dlp + gallery-dl + ffmpeg. Caddy chạy container riêng (docker compose).

## 4. Thành phần

| Module (`src/…`) | Trách nhiệm |
|---|---|
| `main.rs`, `config.rs` | Khởi động, đọc cấu hình từ biến môi trường, dựng router |
| `platform.rs` | Nhận diện nền tảng từ URL, chuẩn hoá (bỏ tracking params, mở rộng link rút gọn `vt.tiktok.com`, `fb.watch`, `instagr.am`) |
| `extractor/mod.rs` | `trait Extractor { async fn extract(&self, url: &NormalizedUrl) -> Result<MediaInfo, ExtractError> }` + router chọn extractor |
| `extractor/ytdlp.rs` | Gọi yt-dlp subprocess, parse JSON, map lỗi stderr → `ExtractError` |
| `extractor/gallerydl.rs` | Gọi gallery-dl `-j` cho bài ảnh, parse JSON |
| `cache.rs` | Cache `NormalizedUrl → MediaInfo` (moka, TTL 10 phút, tối đa ~10k mục) + gộp request trùng đang chạy (single-flight) |
| `token.rs` | Mã hoá / giải mã token tải (§8) |
| `stream.rs` | Proxy stream từ CDN → client: chuyển tiếp `Range`, `Content-Length`, đặt `Content-Disposition` |
| `ratelimit.rs` | Giới hạn theo IP (tower_governor) + giới hạn số stream đồng thời / IP |
| `i18n.rs`, `text.rs` | Chọn ngôn ngữ cho mỗi request, nút `/lang`, dịch lỗi JSON; chữ ngắn hai thứ tiếng (struct). Nội dung dài: `templates/en/…` (D35) |
| `routes/pages.rs` | Các trang HTML (§10) |
| `routes/api.rs` | `/api/resolve` |
| `routes/download.rs` | `/dl/{token}`, `/thumb/{token}` |
| `routes/health.rs` | `/healthz` (sống), `/readyz` (yt-dlp chạy được) |

**Thư viện chính**: `axum`, `tokio`, `reqwest` (stream), `askama`, `tower-http` (nén, static, timeout), `tower_governor`, `moka`, `chacha20poly1305`, `serde`/`serde_json`, `tracing`, `thiserror`.

**Gọi yt-dlp**

```text
yt-dlp --ignore-config --no-cache-dir -J --no-warnings
       --use-extractors instagram,facebook,tiktok   # tắt extractor generic (chống SSRF)
       --socket-timeout 10
       [--proxy $EXTRACT_PROXY_URL]                 # chỉ khi Phase 0 cho thấy cần
       -- <normalized_url>                           # "--" để URL không bị hiểu là option
```

- Semaphore giới hạn số tiến trình đồng thời (`YTDLP_MAX_CONCURRENCY`, mặc định 4). Đo ở Phase 0: ~68 MB RAM peak, khởi động 0,47s, một lượt 2,4–3,3s.
- Hết `YTDLP_TIMEOUT_SECS` (mặc định 20s) thì kill tiến trình.
- Danh sách extractor (đã xác nhận Phase 0): `Instagram,instagram:story,facebook,facebook:reel,FacebookRedirectURL,TikTok,vm.tiktok`.

**Router chọn extractor** (theo URL sau khi đã mở link rút gọn):

| URL | Extractor | Ghi chú |
|---|---|---|
| `tiktok.com/@u/video/…` | yt-dlp | |
| `tiktok.com/@u/photo/…` | gallery-dl | yt-dlp báo `Unsupported URL` |
| `vt.tiktok.com/…`, `vm.tiktok.com/…` | (mở redirect trước) | URL thật quyết định video hay photo |
| `instagram.com/reel/…`, `/p/…`, `/tv/…` | yt-dlp `--ignore-no-formats-error` | Bài ảnh: lấy `thumbnails[-1]` của từng entry làm ảnh gốc; gallery-dl bị 401 |
| `facebook.com/reel/…`, `/watch`, `/videos/…`, `fb.watch` | yt-dlp | |
| `facebook.com/…/posts/…`, `/photo…` | yt-dlp → **fallback gallery-dl** khi `Cannot parse data` / không có video / **đòi đăng nhập** | Bài viết có thể chứa video hoặc ảnh. M9: FB thỉnh thoảng (2/~10 lượt) trả yt-dlp `only available for registered users` cho bài **công khai**; các lượt khác `Cannot parse data` → gallery-dl lấy được |
| `facebook.com/share/r/…`, `/share/v/…`, `/share/p/…` | (mở redirect trước) | Đã thử 6 link thật (2026-11-30): ra `/reel/…`, `/<user>/videos/…`, `/groups/…/permalink/…`, `story.php?…` |

Mở link rút gọn: `reqwest` với redirect policy giới hạn (≤ 5 bước), **mỗi bước phải nằm trong whitelist domain** (chống SSRF qua redirect). Request gửi `User-Agent` của Chrome **kèm** `Sec-Fetch-Mode: navigate`, `Sec-Fetch-Dest: document`, `Sec-Fetch-Site: none`: thiếu các header này, Facebook trả `400` cho `facebook.com/share/…` và `fb.watch` (2026-11-30).

## 5. Luồng xử lý

### 5.1 Phân tích link

```mermaid
sequenceDiagram
    participant B as Trình duyệt
    participant S as Rust app
    participant C as Cache
    participant Y as yt-dlp
    B->>S: POST /api/resolve {url}
    S->>S: rate limit, kiểm tra domain, chuẩn hoá URL
    S->>C: get(normalized_url)
    alt có trong cache
        C-->>S: MediaInfo
    else chưa có
        S->>Y: yt-dlp -J (qua semaphore, timeout)
        Y-->>S: JSON
        S->>S: chọn định dạng (§9), tạo MediaInfo
        S->>C: put(normalized_url, MediaInfo)
    end
    S->>S: tạo token cho từng định dạng + thumbnail
    S-->>B: 200 {items[], formats[] kèm download_url}
```

### 5.2 Tải file

```mermaid
sequenceDiagram
    participant B as Trình duyệt
    participant S as Rust app
    participant CDN as CDN nền tảng
    B->>S: GET /dl/{token} (có thể kèm Range)
    S->>S: giải mã + kiểm tra hạn token, giới hạn stream/IP
    S->>CDN: GET media_url (header từ token, chuyển tiếp Range)
    CDN-->>S: 200/206 + body
    S-->>B: 200/206, Content-Disposition: attachment; filename*=...
    Note over S,B: Stream từng chunk, không ghi đĩa,<br/>bộ nhớ ~ vài trăm KB / lượt tải
```

Với định dạng **HD ghép**, token chứa 2 nguồn (hình + tiếng); server chạy `ffmpeg -c copy … -f mp4 pipe:1` và stream stdout của ffmpeg về client (không `Content-Length`, không `Range`).

### 5.3 Tải tất cả

Bài nhiều media có nút **"Tải tất cả (N)"** mở ra các lựa chọn. Trang tự chọn mặc định theo thiết bị, người dùng vẫn đổi được:

| Cách | Hoạt động | Hợp với | Hạn chế |
|---|---|---|---|
| **Lưu vào Ảnh / Thư viện** (mặc định trên điện thoại) | JS tải lần lượt từng file qua `/dl/{token}` (cùng domain) thành `Blob` → `navigator.share({ files })` → bảng chia sẻ của hệ điều hành → "Lưu N ảnh/video" | iPhone (Safari), Android Chrome | Dữ liệu nằm trong RAM điện thoại → giới hạn tổng dung lượng (mặc định ~150 MB), vượt thì đề xuất ZIP. Một số máy không hỗ trợ chia sẻ file → ẩn lựa chọn này (`navigator.canShare`) |
| **Tải lần lượt** (mặc định trên máy tính) | JS kích hoạt tải từng file, cách nhau ~400 ms | Chrome/Edge/Firefox máy tính, Android | Trình duyệt hỏi "Cho phép tải nhiều file" ở lần đầu; iPhone Safari xử lý kém → không dùng mặc định trên iOS |
| **ZIP** | `GET /zip/{token}` → server stream ZIP (không nén lại vì jpg/mp4 đã nén sẵn) | Mọi thiết bị, bài rất nhiều file / dung lượng lớn | Phải giải nén; trên iPhone file vào app Tệp |

Chi tiết:

- **Hai bước trên iOS**: Safari chỉ cho gọi `navigator.share` ngay sau một lần bấm, mà tải file mất vài giây làm mất "lượt bấm" đó. Vì vậy luồng là: bấm "Tải tất cả" → thanh tiến độ "Đang chuẩn bị 12/29…" → hiện nút **"Lưu vào Ảnh"** → người dùng bấm lần nữa để mở bảng chia sẻ.
- Tải song song tối đa 3 file một lúc, có thanh tiến độ, nút Huỷ.
- Có cùng cơ chế cho **một file**: trên iPhone, nút "Lưu vào Ảnh" giải quyết chuyện file tải về chỉ vào app Tệp (§11).
- Video HD ghép (VP9/AV1) không đưa vào "Lưu vào Ảnh" mặc định trên iOS, vì app Ảnh có thể không nhận; mặc định dùng bản h264.
- ZIP: tên file `<tiêu đề bài>.zip` (không có tiêu đề: `pastego_<nền tảng>_<id>.zip`, M4), bên trong đánh số `01.jpg`, `02.jpg`, … `audio.mp3`. Giới hạn tổng `MAX_ZIP_MB` (mặc định 1000; tối đa ~4 GB vì không dùng ZIP64).

## 6. API

### `POST /api/resolve`

Request:
```json
{ "url": "https://www.instagram.com/reel/XXXX/?igsh=abc" }
```
`url` có thể là **cả một tin nhắn** (Phase 2, ADR-13): `"xem này https://vt.tiktok.com/ZS…/ hài quá"`. `platform::extract_url` lấy link đầu tiên thuộc whitelist (bỏ dấu câu, ngoặc, emoji dính; bỏ qua link trang khác); văn bản có khoảng trắng mà không có link → `400 NO_LINK_FOUND`, văn bản một chữ giữ lỗi của `normalize`. Body ≤ 16 KB, chỉ tìm trong 12 KB đầu.

Response `200` (`src/routes/api.rs` — kiểu response riêng, **không bao giờ** gửi `MediaInfo`/`Remote`: URL video/âm thanh và mọi header/cookie chỉ ra ngoài **bên trong token**; riêng `thumbnail_url` là URL CDN trực tiếp, và với ảnh thì đó chính là ảnh gốc — chấp nhận được vì là ảnh công khai, server vẫn chỉ tải những gì nằm trong token):
```json
{
  "url": "https://www.instagram.com/reel/XXXX",
  "platform": "instagram",
  "id": "XXXX",
  "title": "…",
  "author": "username",
  "duration": 15.2,
  "items": [
    {
      "index": 0,
      "kind": "video",
      "thumbnail_url": "https://…fbcdn.net/…jpg",
      "formats": [
        { "label": "HD", "ext": "mp4", "resolution": null, "filesize": null,
          "has_audio": true, "compat": "universal", "download_url": "/dl/<token>" },
        { "label": "1080p", "ext": "mp4", "resolution": 1080, "filesize": null,
          "has_audio": true, "compat": "limited", "download_url": "/dl/<token>" }
      ]
    }
  ],
  "zip_url": "/zip/<token>",
  "expires_in": 3600
}
```

- `url`: link **đã lấy** từ văn bản, đã chuẩn hoá, **chưa** mở link rút gọn (khớp với điều người dùng thấy trong tin nhắn); giao diện hiện "Đã lấy link: …".
- `zip_url` chỉ có khi bài có ≥ 2 file đơn (item chỉ có bản ghép bị bỏ khỏi ZIP); tên trong ZIP: `01.jpg`, `02.mp4`, …, `audio.mp3`.
- `thumbnail_url` là URL CDN trực tiếp (xem `/thumb` bên dưới). `kind`: `video` | `image` | `audio`; `compat`: `universal` | `limited`.
- Body sai (không phải JSON, thiếu `url`, sai `Content-Type`) → `400 INVALID_URL` theo đúng định dạng lỗi §14.
- Cache (`src/cache.rs`, moka): khoá = URL đã chuẩn hoá **sau** khi mở link rút gọn, TTL 10 phút, 10 000 mục; nhiều request cùng lúc cho một bài → extractor chạy 1 lần; lỗi không được cache; request dẫn đầu bị huỷ (điện thoại ngắt) thì request đang chờ tự chạy lại, không treo (có test).

Lỗi: `4xx/5xx` với `{ "error": { "code": "PRIVATE_OR_LOGIN_REQUIRED", "message": "…" } }` (§14).

### `GET /dl/{token}`
- `200` hoặc `206` (khi có `Range`) — body là file, **stream** (không đệm cả file, không ghi đĩa). `src/stream/`.
- **Bản thường (`Source::Direct`)**: gửi lên CDN **chỉ** header trong token + `Range` hợp lệ (một khoảng `bytes=…`) + `If-Range`; không bao giờ chuyển header của điện thoại. Trả về **chỉ** `Content-Length`, `Content-Range`, `Accept-Ranges`, `ETag`, `Last-Modified` của CDN (không `Set-Cookie`, CORS, `Content-Encoding`) + header của mình: `Content-Type` (theo đuôi file), `Content-Disposition: attachment; filename="ascii.mp4"; filename*=UTF-8''<tên-utf8>`, `Cache-Control: private, no-store`, `X-Content-Type-Options: nosniff`. CDN 403/401/429 → `UPSTREAM_BLOCKED`, 404/4xx khác → `NOT_FOUND`, 416 → chuyển nguyên 416.
- **Bản ghép (`Source::Muxed`)**: ffmpeg (§9.7) → 200, không `Content-Length`, `Accept-Ranges: none`. Chờ byte đầu tiên **trước** khi gửi header (tối đa 30s) để lỗi CDN vẫn trả được mã lỗi đúng.
- **Giới hạn dung lượng**: biết trước (`Content-Length`, hoặc **tổng** trong `Content-Range` khi 206) mà vượt `MAX_FILESIZE_MB` → `413 TOO_LARGE`; không biết trước → đếm byte khi stream, vượt thì **cắt kết nối**.
- Hỏng giữa chừng (CDN lỗi hoặc đứt, CDN im lặng quá 30s, ffmpeg thoát với mã lỗi, vượt dung lượng) → **cắt kết nối** chứ không kết thúc êm, để điện thoại báo tải lỗi thay vì lưu file thiếu.
- `410 Gone` khi token hết hạn → giao diện tự gọi lại `/api/resolve`. Token `/zip` gửi vào `/dl` → `400 INVALID_TOKEN`.
- Kiểm chứng với CDN thật ở M6: TikTok video có cookie (h264 576×1024), IG reel ghép 1080p (VP9 + AAC, 3,5 MB), FB reel ghép 1440p AV1 (stream bình thường, đọc 21 MB rồi ngắt → ffmpeg bị kill), ảnh + MP3 slideshow TikTok chỉ với `Referer`, `Range: bytes=1000000-` → 206 đúng phần còn lại.
- **Mở thẳng bằng trình duyệt** (Phase 2): lỗi của `/dl`, `/zip` với `Sec-Fetch-Mode: navigate` (hoặc không có header đó mà `Accept` có `text/html`) → **trang lỗi HTML** tiếng Việt cùng mã HTTP, giữ `Retry-After`; `fetch()` vẫn nhận JSON. Middleware `pages::html_errors_for_browsers` đọc `ErrorCode` mà `AppError` gắn vào extensions của response.
- Lưu ý: axum trả lời `HEAD` bằng chính handler `GET` → `HEAD` vào link HD sẽ khởi động rồi kill ffmpeg. Không được bọc `/dl` bằng lớp nén (hỏng `Range`/`Content-Length`).

### `GET /thumb/{token}` (dự phòng)
Phase 0 xác nhận cả ba CDN cho nhúng ảnh từ domain khác (`CORP: cross-origin` hoặc không đặt) → mặc định `thumbnail_url` là **URL CDN trực tiếp**, `<img referrerpolicy="no-referrer">`. `/thumb` chỉ bật khi một nền tảng đổi chính sách (cấu hình theo nền tảng). **Chưa làm** (dời khỏi Phase 1): chỉ làm khi một CDN đổi CORP / chặn nhúng — `Job::File` + `/dl` đã có sẵn phần stream, chỉ cần thêm route và token cho thumbnail.

### `GET /zip/{token}`
Stream file ZIP (không nén lại) gồm toàn bộ ảnh/video của một bài (§5.3). Không ghi đĩa: tải lần lượt từng file từ CDN và ghi thẳng vào luồng ZIP. `/api/resolve` trả thêm `zip_url` khi bài có từ 2 media trở lên.

- Bộ ghi ZIP tự viết (`src/stream/zip.rs`, APPNOTE 6.3): mỗi file = local header (cờ bit 3 "data descriptor" + bit 11 "tên UTF-8") + dữ liệu + data descriptor (CRC32, kích thước); cuối cùng là central directory + end record. Quyền file Unix `rw-r--r--`, ngày giờ theo kiểu MS-DOS (UTC).
- **Method 8 (deflate) chỉ gồm các khối "không nén"** (RFC 1951 §3.2.4: mỗi ≤ 65 535 byte thêm khung 5 byte, cuối mỗi file một khối rỗng `01 00 00 FF FF`) — vẫn không nén, không tốn CPU (+5 byte/64 KB). Bản đầu dùng method 0 (*stored*) bị Java `ZipInputStream` (đọc từ đầu đến cuối, phổ biến trên Android) từ chối: "only DEFLATED entries can have EXT descriptor". Kiểm chứng bằng crate `zip`, `unzip -t`, `zipfile` của Python và Java `ZipInputStream` (`tests/support/ZipStreamCheck.java`). Thay cho `async_zip` (phương án dự phòng trong plan): toàn bộ trạng thái nằm trong body stream nên điện thoại ngắt là dừng tải ngay, lỗi là cắt kết nối.
- File đầu tiên được mở **trước** khi trả header (CDN từ chối → mã lỗi bình thường). File sau lỗi / bị cắt / ngoài danh sách CDN / vượt `MAX_ZIP_MB` → **cắt kết nối** (không bao giờ ra ZIP "hợp lệ" mà thiếu file). File nào có `Content-Length` vượt hạn mức còn lại → dừng ngay, không tải.
- Không `Content-Length`, `Accept-Ranges: none`. Tên trong ZIP được lọc lại (chống "zip slip" `../`).
- Đo thật ở M7: ZIP slideshow TikTok 30 file / 1,8 MB → 6,6 s (tuần tự); carousel IG 6 ảnh / 1,9 MB → 0,6 s.

### `GET /share?url=…&text=…&title=…` (PWA Share Target)
Nhận link từ menu "Chia sẻ" của Android (sau khi cài PWA). Ghép `url`, `text`, `title` rồi `extract_url` → trang chủ với **link đã chuẩn hoá** điền sẵn + `data-autostart`; JS xoá query khỏi thanh địa chỉ rồi gọi `/api/resolve` như khi dán (cùng rate limit; `/share` không gọi extractor). Không thấy link → trang chủ + thông báo. Query hỏng vẫn ra trang (`RawQuery` + `form_urlencoded`). `noindex`.

### Trang và file tĩnh (Phase 2–3)
Mọi trang nằm trong **một danh sách** (`src/site.rs`: đường dẫn, tên, tiêu đề, mô tả, `indexable`, ngày cập nhật, cột footer). Route, footer, sitemap và test đều đọc danh sách này; route của trang được dựng từ chính danh sách. Trang trong danh sách được **dựng một lần lúc khởi động** (`src/page_cache.rs`) và trả kèm `ETag` yếu; `If-None-Match` khớp → `304` không thân (ADR-18).

| Đường dẫn | Nội dung | Cache |
|---|---|---|
| `/` | Trang chủ: công cụ dán + "Tải theo nền tảng" | `no-cache` + `ETag` |
| `/tai-video-tiktok`, `/tai-video-instagram`, `/tai-video-facebook` | Landing page: cùng công cụ, hướng dẫn + câu hỏi riêng | `no-cache` + `ETag` |
| `/huong-dan-cai-dat`, `/cau-hoi-thuong-gap` | Hướng dẫn cài PWA; FAQ (mỗi câu là `<details id>`) | `no-cache` + `ETag` |
| `/dieu-khoan-su-dung`, `/chinh-sach-quyen-rieng-tu`, `/ban-quyen`, `/lien-he` | Trang pháp lý (email, tên vận hành, giới hạn lấy từ `Config`) | `no-cache` + `ETag` |
| `/offline` | Trang service worker trả khi mất mạng (`noindex`) | `no-cache` + `ETag` |
| `/robots.txt`, `/sitemap.xml` | Dựng lúc khởi động từ danh sách trang + `PUBLIC_BASE_URL` | `public, max-age=3600` |
| `/static/<tên>.<hash10>.<đuôi>` | JS, icon — gói trong binary (`include_bytes!`) | `public, max-age=31536000, immutable` |
| `/manifest.webmanifest`, `/sw.js` | Tạo lúc khởi động từ tên file có hash | `no-cache` |
| đường dẫn lạ | 404 **HTML**; riêng `/api/*`, `/dl/*`, `/zip/*` vẫn 404 JSON | — |

CSS (`static/app.css`, ~15 KB, nén ~4 KB) nằm trong `<style>` của mọi trang. Nén gzip/br chỉ cho các route trên, không bao giờ cho `/dl`, `/zip`.

### `GET /healthz`, `GET /readyz`

- `/healthz` → `200 {"status":"ok","version":"…"}`: tiến trình còn sống, trả lời HTTP (dùng cho uptime từ bên ngoài).
- `/readyz` → `200 {"status":"ready","tools":{"yt-dlp":"ok","gallery-dl":"ok","ffmpeg":"ok"}}` hoặc `503` với `"status":"not_ready"` và từng công cụ `ok` / `failed` / `unknown` (chưa kiểm tra lần nào). Dùng cho healthcheck Docker (Phase 4).
- `/readyz` **không chạy tiến trình nào**: một task nền (`src/readiness.rs`) chạy `--version` (`-version` với ffmpeg) của 3 công cụ lúc khởi động và mỗi 60 s (mỗi lần tối đa 10 s), lưu kết quả vào biến atomic; handler chỉ đọc. Tránh việc ai cũng bắt server sinh tiến trình được, và tránh readiness "nhấp nháy" khi máy đang tải nặng. Không trả đường dẫn công cụ; không bị rate limit.

## 7. Mô hình dữ liệu

```rust
enum Platform { Instagram, Facebook, TikTok }

struct NormalizedUrl { platform: Platform, url: Url }

struct MediaInfo {               // src/model.rs
    platform: Platform,
    id: String,
    title: Option<String>,      // dòng đầu của description, không có thì title (≤ 100 ký tự)
    author: Option<String>,
    duration: Option<f64>,
    items: Vec<MediaItem>,
}                               // (không có fetched_at: TTL do moka lo, M5)

struct MediaItem {
    index: usize,
    kind: MediaKind,            // Video | Image | Audio (nhạc nền slideshow TikTok)
    thumbnail: Option<Remote>,
    formats: Vec<Format>,       // đã lọc + sắp xếp (§9); formats[0] = mặc định, xem được mọi nơi
}

struct Format {
    label: String,              // "540p", "HD", "SD", "Ảnh gốc", "MP3"
    ext: String,                // mp4 | jpg | png | mp3
    resolution: Option<u32>,    // CẠNH NGẮN (1080 cho 1080×1920); None khi nền tảng không cho biết
    filesize: Option<u64>,
    has_audio: bool,
    compat: Compat,             // Universal (h264/jpg/mp3) | Limited (h265/VP9/AV1)
    source: Source,
}

enum Source {
    Direct(Remote),                         // progressive / ảnh / mp3
    Muxed { video: Remote, audio: Remote }, // HD: ffmpeg ghép khi stream
}

struct Remote {                 // đủ để server tự tải lại
    url: Url,
    headers: Vec<(String, String)>,   // chỉ giữ User-Agent, Referer + Cookie (TikTok, đã bỏ ngoặc kép)
}
```

## 8. Token tải

**Thiết kế: token tự chứa, mã hoá** (không cần tra cache khi tải).

- Nội dung (`src/token.rs`): `{ v: 1, exp, job }` với `job` = `File { source: Source, filename, kind }` (cho `/dl`) hoặc `Zip { filename, entries: [{ name, remote: Remote }] }` (cho `/zip` — chỉ file đơn `Remote`, không ghép ffmpeg trong ZIP) → JSON → **nén deflate** → mã hoá **XChaCha20-Poly1305** → base64url (không padding).
- Bố cục byte: `[định dạng = 1][nonce ngẫu nhiên 24 byte][ciphertext + tag 16 byte]`; byte định dạng là dữ liệu kèm (AAD) nên cũng được xác thực. Thứ tự mở: độ dài (≤ 16 KB) → base64 → byte định dạng → giải mã khoá hiện tại rồi khoá cũ → giải nén (≤ 1 MB) → JSON → `v` → `exp`. Lỗi trước bước giải mã → `INVALID_TOKEN` (400). Token **thật** (giải mã được) mà quá hạn, **hoặc** không đọc được vì do bản build khác tạo ra (đổi `v`/cấu trúc `Job` sau deploy) → `TOKEN_EXPIRED` (410) để giao diện tự phân tích lại link.
- Nén trước khi mã hoá là chấp nhận được ở đây: bí mật duy nhất trong token là cookie phiên TikTok mới cho từng lần trích xuất; việc chính của token là chống sửa, không phải giấu.
- Độ dài đo ở M4 với URL CDN thật (Phase 0): TikTok video 1 128 ký tự · IG reel 1 603 · IG/FB ghép 2 URL 1 694 / 1 632 · ZIP 6 ảnh IG 2 044 · **ZIP 29 ảnh + mp3 TikTok 2 855** (không nén: ~14,8 KB). Trường hợp xấu nhất (30 URL ngẫu nhiên 300 ký tự): 8 662.
- `exp`: **60 phút**. Phase 0 đo thời hạn URL CDN: IG/FB `oe=` ≈ +35h…+107h, TikTok `expire=` ≈ +48h → 60 phút an toàn, đủ để người dùng mở trang lâu rồi mới bấm tải.
- `Remote.headers` cho TikTok **bắt buộc** gồm `Referer` + `Cookie: tt_chain_token=…`. Giá trị cookie từ yt-dlp có dạng `tt_chain_token="…"` → **phải bỏ dấu ngoặc kép**, nếu không CDN trả 403.
- Lợi ích:
  - Người dùng không đọc/sửa được URL đích → server **không thể bị dùng làm proxy mở**.
  - Không phụ thuộc cache → **nhiều instance** sau load balancer vẫn chạy đúng (§17).
- Đánh đổi: token dài (1–3 KB, xem số đo ở trên), về lý thuyết vẫn ổn với URL path. **Chưa kiểm chứng**: thử trên điện thoại thật ở Phase 2, qua Caddy ở Phase 4.
- Đổi khoá: `TOKEN_KEY` (32 byte, base64 — `openssl rand -base64 32`) + `TOKEN_KEY_PREVIOUS` để xoay khoá không làm hỏng token đang dùng. Thiếu `TOKEN_KEY` → khoá ngẫu nhiên mỗi lần khởi động + cảnh báo (chỉ dùng cho dev: khởi động lại là mọi link cũ thành `INVALID_TOKEN`). Khoá không bao giờ xuất hiện trong log / thông báo lỗi.
- Tên file (`src/filename.rs`): `<tiêu đề> - <NN nếu nhiều item> - <nhãn nếu là video>.<ext>`, tiêu đề đã lọc ký tự cấm, ký tự điều khiển và ký tự đảo chiều vô hình (U+202E…), cắt ≤ 150 byte; `Content-Disposition: attachment; filename="<ASCII>"; filename*=UTF-8''<percent-encode>`.

## 9. Chọn định dạng

Quy tắc (đã cập nhật theo Phase 0):

1. **Progressive** = có cả hình và tiếng trong một file → stream thẳng, hỗ trợ `Range`/tải tiếp. Nhận diện:
   - `vcodec != "none"` **và** `acodec != "none"` — lưu ý giá trị `null` nghĩa là **chưa rõ**, không phải "không có". IG (`1/2/3`) và FB (`sd/hd`) đều là `null` nhưng thực tế là h264 + aac.
   - Loại format DASH tách (`vcodec="none"` hoặc `acodec="none"`).
2. **TikTok**: loại format `download` (bản có watermark). Đưa ra 2 lựa chọn: **"HD" (h265, tới 1080p)** và **"Tương thích" (h264)**.
3. Ưu tiên `mp4` + `h264` cho lựa chọn mặc định (xem được trên mọi điện thoại).
4. Gộp trùng (IG trả 3 format progressive giống hệt); tối đa 3 lựa chọn mỗi item. Nhãn độ phân giải lấy theo **cạnh ngắn**, làm tròn xuống mức chuẩn (TikTok 576×1024 → "540p"). Bản ghép chỉ được đưa ra khi hình lớn hơn bản progressive; IG/FB progressive không có kích thước → **giả định 720p** (đo ở Phase 0). Kết quả M3: TikTok `540p` + `1080p` (h265) · IG `HD` + `1080p` (ghép) · FB `HD` + `1440p` (ghép) + `SD`. Khi `height` là `null` (IG/FB progressive): xếp hạng theo `format_id` (`hd` > `sd`), nhãn hiển thị "HD"/"SD" thay vì "720p".
5. Bỏ định dạng vượt `MAX_FILESIZE_MB`.
6. **Ảnh**: IG lấy `thumbnails[-1]` (ảnh gốc, không có tham số cắt `s…x…`/`p…x…`); TikTok/FB lấy từ gallery-dl. TikTok slideshow kèm 1 file mp3 nhạc nền → lựa chọn "Tải nhạc".
7. **HD bằng ghép ffmpeg** (IG 1080p VP9, FB tới 1440p AV1), lệnh thật trong `src/stream/mux.rs`: `ffmpeg -nostdin -hide_banner -loglevel error` + cho **mỗi** input `-protocol_whitelist https,tls,tcp -rw_timeout 30000000 [-user_agent …] [-headers "Referer: …\r\nCookie: …\r\n"] -i <url>` + `-map 0:v:0 -map 1:a:0 -c copy -xerror -movflags frag_keyframe+empty_moov -f mp4 pipe:1`. **`-xerror` bắt buộc**: thiếu nó, ffmpeg coi kết nối CDN bị đứt giữa chừng là kết thúc bình thường (exit 0) → điện thoại lưu nửa video như tải xong (có test). `-rw_timeout`: CDN im lặng 30s thì bỏ, không giữ chỗ ffmpeg mãi. Hết chỗ (`FFMPEG_MAX_CONCURRENCY`) → chờ tối đa 10s rồi `503 BUSY`. Phase 0 đo: 0,4s, ~66 MB RAM cho reel 13s. Đánh đổi: không có `Content-Length`, không tải tiếp được; VP9/AV1 có thể không xem được trên iPhone cũ → hiển thị nhãn "HD (có thể không tương thích một số máy)". **Đã chốt: có trong MVP.** Lựa chọn mặc định vẫn là bản h264; HD là lựa chọn thêm. ffmpeg chạy chung semaphore với nhóm "tác vụ nặng" (`FFMPEG_MAX_CONCURRENCY`, mặc định 4) và bị kill khi client ngắt kết nối.

| Nền tảng | Progressive tốt nhất (Phase 0) | Cao nhất nếu ghép |
|---|---|---|
| Instagram | 720p h264 | 1080p VP9 |
| Facebook | 720p h264 (`hd`) | 1440p AV1 |
| TikTok | 1080p h265 / 540p h264 | – (đã progressive) |

## 10. Đa ngôn ngữ & định tuyến trang

> **Đã thay bằng D35 (2026-12-09):** trang đã khoá (D29, D30) nên không cần SEO cho bản tiếng Anh. Hai ngôn ngữ **dùng chung địa chỉ**: cookie `pg_lang` → `Accept-Language` → tiếng Việt; nút `EN | VI` (`/lang/{vi|en}?next=`); không có `/en/…`, không `hreflang`, không banner gợi ý. Phần dưới giữ lại để biết lịch sử. Chi tiết: [phase-5-plan.md §5](phases/phase-5-plan.md).

**Cách hiển thị đúng ngôn ngữ theo người tìm kiếm**: mỗi ngôn ngữ có URL riêng, khai báo `hreflang`. Google sẽ tự đưa bản tiếng Việt cho người tìm bằng tiếng Việt và bản tiếng Anh cho người tìm bằng tiếng Anh. Không tự redirect theo IP/`Accept-Language` (Google khuyên không làm vì bot có thể không index được bản còn lại).

- Truy cập thẳng tên miền (không qua Google): nếu `Accept-Language` ưu tiên tiếng Anh mà đang ở bản Việt → hiện **banner gợi ý** "View in English", không ép chuyển. Lựa chọn được nhớ bằng `localStorage`.
- Mỗi trang có `<link rel="alternate" hreflang="vi">`, `hreflang="en"`, `hreflang="x-default"` (→ bản Việt).

| Trang | Tiếng Việt (gốc `/`) | Tiếng Anh (`/en/`, Phase 5) |
|---|---|---|
| Trang chủ (mọi nền tảng) | `/` | `/en/` |
| Instagram | `/tai-video-instagram` | `/en/instagram-video-downloader` |
| Facebook | `/tai-video-facebook` | `/en/facebook-video-downloader` |
| TikTok | `/tai-video-tiktok` | `/en/tiktok-video-downloader` |
| Hướng dẫn cài app (PWA) | `/huong-dan-cai-dat` | `/en/install-app` |
| FAQ | `/cau-hoi-thuong-gap` | `/en/faq` |
| Điều khoản | `/dieu-khoan-su-dung` | `/en/terms` |
| Quyền riêng tư | `/chinh-sach-quyen-rieng-tu` | `/en/privacy` |
| Bản quyền / DMCA | `/ban-quyen` | `/en/copyright` |
| Liên hệ | `/lien-he` | `/en/contact` |

Slug tiếng Việt đã chốt ở Phase 3 (M19) theo gợi ý tìm kiếm của Google: đúng như bảng trên. Slug tiếng Anh chốt ở Phase 5.

## 11. PWA

- `manifest.webmanifest` (`src/routes/pwa.rs`): `id "/"`, tên, icon (192/512 `any` + 512 `maskable`, PNG vẽ từ SVG bằng `scripts/make-icons.sh`), `display: standalone`, `theme_color #6a2bf0`, `background_color #f5f4fe`, `start_url: /?source=pwa`, `lang: vi`. iOS: `<link rel="apple-touch-icon">` 180 px (tràn viền, không trong suốt).
- **Share Target** (Android Chrome/Edge): `"share_target": { "action": "/share", "method": "GET", "params": { "title": "title", "text": "text", "url": "url" } }` — app IG/TikTok thường chia sẻ link trong trường `text`, nên `/share` tìm link trong cả ba trường (§6).
- **iOS**: không hỗ trợ Share Target. Hướng dẫn: Safari → Chia sẻ → "Thêm vào MH chính"; dùng nút **"Dán"** (Clipboard API, cần người dùng bấm).
- **Service worker** (`static/sw.js`, server điền version + danh sách file): cài thì cache `/offline` + `app.js` + logo; `/static/*` cache trước; mở trang → mạng trước, mất mạng → `/offline`; **không** gọi `respondWith` cho `/api/`, `/dl/`, `/zip/`, `/share` (stream file lớn, `Range`, link có hạn). Version = hash(CSS + tên mọi file tĩnh) → mỗi build là worker mới; `skipWaiting` + `clients.claim`, xoá cache cũ ở `activate`.
- **Trang hướng dẫn** `/huong-dan-cai-dat`: cả hai hướng dẫn nằm trong HTML (`<details>`), `install.js` mở đúng phần theo máy, nút "Cài PasteGo" dùng `beforeinstallprompt`; icon minh hoạ là SVG nhỏ ngay trong câu (không ảnh chụp màn hình). Link ở header + gợi ý ở trang chủ ẩn khi đang chạy như app (`display-mode: standalone`).
- Trên iPhone, tải bình thường thì file vào app **Tệp (Files)**. Nút **"Lưu vào Ảnh"** (Web Share, §5.3) lưu thẳng vào app Ảnh; FAQ vẫn hướng dẫn cách chuyển từ Tệp sang Ảnh cho máy không hỗ trợ.

## 12. SEO

- SSR toàn bộ nội dung; JS chỉ để gọi API và cải thiện trải nghiệm.
- Mỗi landing page: `<title>`, meta description, H1 theo từ khoá; nội dung hướng dẫn + FAQ thật (không nhồi từ khoá).
- `sitemap.xml`: đúng các trang `indexable` của danh sách trang, `<lastmod>` = ngày cập nhật nội dung (Phase 5 thêm `xhtml:link` hreflang). `robots.txt`: chặn `/api/`, `/dl/`, `/zip/`, `/thumb/`, `/share`, trỏ tới sitemap.
- Canonical tuyệt đối từ `PUBLIC_BASE_URL` (kiểm lúc khởi động: `http(s)`, chỉ gốc tên miền); trang `noindex` (`/share`, `/offline`, lỗi) **không** có canonical / OG / JSON-LD.
- Open Graph / Twitter card (ảnh 1200×630 `static/og/og-default.png`, vẽ từ `og.svg`); schema.org `WebApplication` (trang chủ, không đánh giá / số người dùng) + `BreadcrumbList` (trang con, khớp breadcrumb hiện trên trang). Không dùng `FAQPage` (Google chỉ hiện cho trang chính phủ / y tế từ 2023).
- Liên kết nội bộ: footer 3 cột (Tải video · Trợ giúp · Thông tin), trang chủ → 3 landing page, landing ↔ nhau, FAQ ↔ hướng dẫn cài, thông báo lỗi → câu FAQ tương ứng.
- Core Web Vitals: CSS inline phần trên màn hình đầu tiên, font hệ thống, ảnh có kích thước cố định, JS `defer`.
- Tên miền riêng, không chứa nhãn hiệu của nền tảng.

## 13. Bảo mật & chống lạm dụng

| Mối đe doạ | Biện pháp |
|---|---|
| SSRF / dùng server tải URL bất kỳ | Whitelist domain trong `platform.rs`; `--use-extractors` chỉ 3 nền tảng; `--` trước URL; `/dl` chỉ nhận token do server mã hoá; URL trong token phải là https thuộc **danh sách CDN** (`src/stream/mod.rs`: `fbcdn.net`, `cdninstagram.com`, `tiktokcdn.com`, `tiktokcdn-us.com`, `tiktok.com`, `tiktokv.com`, `ibyteimg.com`; ngoài danh sách → 500 + log `error` kèm host), redirect của CDN tối đa 3 bước và cũng phải trong danh sách. **Kẽ hở chấp nhận**: ffmpeg tự đi theo redirect HTTP mà không kiểm tra danh sách (chỉ bị giới hạn giao thức `https,tls,tcp`); dòng lệnh ffmpeg chứa URL ký số + cookie nên thấy được qua `ps` / `/proc/*/cmdline` trên máy chủ — chấp nhận được khi chạy trong container riêng (Phase 4) |
| Spam `/api/resolve` | Rate limit theo client (`src/limits.rs`, crate `governor`; mặc định 10 req/phút, burst 5 — `RATE_LIMIT_RESOLVE_PER_MIN` / `_BURST`), kiểm tra **trước** khi đọc body nên request hỏng cũng bị tính; body ≤ 16 KB (tin nhắn, Phase 2); cả lượt resolve ≤ `RESOLVE_TIMEOUT_SECS` (30s) → `504 TIMEOUT`; single-flight cho URL trùng; Turnstile chỉ thêm khi cần |
| Chiếm băng thông | Tối đa `MAX_STREAMS_PER_IP` (3) lượt `/dl` + `/zip` đồng thời mỗi client — "chỗ" nằm trong body response, trả lại khi tải xong hoặc client ngắt; lượt thứ 4 → `429 TOO_MANY_DOWNLOADS`; `MAX_FILESIZE_MB` (mặc định 500); `MAX_DURATION_SECS` |
| Chèn tham số vào yt-dlp | Không nối chuỗi shell — truyền mảng tham số qua `tokio::process::Command`; URL đã chuẩn hoá |
| Lộ IP thật của client sai / giả IP | Chỉ đọc `X-Forwarded-For` khi kết nối đến từ `TRUSTED_PROXIES` (mặc định `127.0.0.1, ::1`; Phase 4 phải đặt địa chỉ container Caddy); đọc **từ phải sang trái**, bỏ qua proxy tin cậy, lấy địa chỉ đầu tiên không tin cậy (phần bên trái do client tự viết); gặp giá trị hỏng → dùng địa chỉ socket. Mọi địa chỉ chuẩn hoá trước (`::ffff:a.b.c.d` → `a.b.c.d`). "Client" = 1 địa chỉ IPv4 hoặc 1 **mạng IPv6 /64** (một thuê bao có cả /64, đổi địa chỉ tuỳ ý). Rủi ro: nhà mạng di động VN dùng CGNAT (nhiều thuê bao chung 1 IPv4) → giới hạn có thể chặn nhầm người thật; chỉnh ở Phase 4 |
| Lộ token qua log | Không có lớp log URI (URI của `/dl` chính là token); lớp nén chỉ bọc trang + `/static` (nén `/dl` sẽ hỏng `Range`/`Content-Length`) |
| Log chứa dữ liệu cá nhân (Phase 3) | Không IP: `client=` là **mã băm có khoá** (sha256(khoá ngẫu nhiên lúc khởi động ‖ IP), 12 hex), đổi mỗi lần khởi động (ADR-20). Không link / id bài: lỗi của công cụ qua `log_safe` (link → `<url host>`, id sau `[TikTok]` → `<id>`). `LOG_CLIENT_IP=1` ghi IP thật, chỉ để debug (server `warn` khi bật). Test bắt log ở mức `TRACE` (`tests/log_privacy_test.rs`) |
| Nội dung bị khiếu nại bản quyền (Phase 3) | Danh sách gỡ `TAKEDOWN_FILE` (`nền-tảng:id`), tra theo **id extractor trả về** sau khi phân tích (cả khi lấy từ cache) → `451 CONTENT_REMOVED`; đọc lại khi file đổi (kiểm mỗi 60 s), file hỏng → giữ danh sách cũ (ADR-19). `scripts/takedown-key.sh <link>` in đúng dòng cần thêm |
| Header injection qua tên file | Lọc tên file: ASCII an toàn cho `filename`, UTF-8 percent-encode cho `filename*` |
| Lộ khoá | `TOKEN_KEY` qua biến môi trường / Docker secret, không commit |
| XSS | Askama tự escape; JS chỉ gán dữ liệu API bằng `textContent`; CSP chặt: `default-src 'self'`, `script-src 'self'` + **hash** của một script inline duy nhất (`theme.js`, chọn sáng/tối trước khi vẽ trang), CSS inline cũng cho phép bằng **hash** (không `'unsafe-inline'`, không thuộc tính `style=""`), `img-src 'self' data: blob:` + các host CDN **dựng từ danh sách CDN** của `src/stream/mod.rs` (thumbnail nhúng thẳng, ADR-9), `frame-ancestors 'none'`, `base-uri 'none'`; `Referrer-Policy: no-referrer`, `Permissions-Policy` tắt camera/mic/vị trí. JSON server chèn vào `<script type="application/json">` đổi `<` → `\u003c` (`script_json`). Kiểm chứng: test hash CSP từ HTML thật; Playwright bắt sự kiện `securitypolicyviolation`; thử link thật (TikTok, IG) bằng Claude in Chrome: 0 vi phạm |

## 14. Xử lý lỗi

| Mã | HTTP | Khi nào | Thông điệp cho người dùng |
|---|---|---|---|
| `INVALID_URL` | 400 | Không phải URL hợp lệ | Link không hợp lệ |
| `NO_LINK_FOUND` | 400 | Văn bản dán (có khoảng trắng) không chứa link IG/FB/TikTok nào (Phase 2) | Không tìm thấy link Instagram, Facebook hoặc TikTok trong nội dung đã dán |
| `UNSUPPORTED_PLATFORM` | 400 | Không thuộc IG/FB/TikTok | Hiện chỉ hỗ trợ Instagram, Facebook, TikTok |
| `PRIVATE_OR_LOGIN_REQUIRED` | 403 | Nội dung private / cần đăng nhập (kể cả bài công khai mà nền tảng đòi đăng nhập với IP máy chủ, ví dụ bài ảnh FB trên AWS) | Không tải được bài viết này (gợi ý: có thể riêng tư; với Facebook, lưu ảnh trong app Facebook) |
| `NOT_FOUND` | 404 | Bài bị xoá / sai link | Không tìm thấy bài viết |
| `RATE_LIMITED` | 429 | Vượt giới hạn `/api/resolve` (kèm `Retry-After` = số giây tới lượt kế tiếp, ≥ 1) | Thử lại sau ít phút |
| `TOO_MANY_DOWNLOADS` | 429 | Quá `MAX_STREAMS_PER_IP` lượt tải cùng lúc (kèm `Retry-After: 10`) | Đang tải nhiều file cùng lúc, chờ file trước xong |
| `UPSTREAM_BLOCKED` | 503 | Nền tảng chặn / giới hạn server | Nền tảng đang chặn tạm thời |
| `TIMEOUT` | 504 | yt-dlp quá thời gian | Quá thời gian xử lý, thử lại |
| `TOO_LARGE` | 413 | Vượt giới hạn dung lượng/thời lượng | File quá lớn |
| `BUSY` | 503 | Hết chỗ chạy ffmpeg (bản HD ghép) sau 10s chờ | Máy chủ đang bận, thử lại sau ít phút |
| `INVALID_TOKEN` | 400 | Token bị sửa / không giải mã được | Link tải không hợp lệ |
| `TOKEN_EXPIRED` | 410 | Token hết hạn | (tự phân tích lại) |
| `CONTENT_REMOVED` | 451 | Bài có trong danh sách gỡ (Phase 3) | Bài này đã được gỡ khỏi PasteGo theo yêu cầu của chủ sở hữu |
| `INTERNAL` | 500 | Còn lại | Có lỗi xảy ra |

Mẫu stderr đã gặp ở Phase 0:

| stderr | Xử lý |
|---|---|
| `ERROR: Unsupported URL` / `No suitable extractor found` | Thử extractor kế tiếp theo router; hết → `UNSUPPORTED_PLATFORM` |
| `[Instagram] …: No video formats found!` | Không còn gặp khi dùng `--ignore-no-formats-error` (bài ảnh) |
| `[facebook] …: Cannot parse data` | Fallback gallery-dl; vẫn lỗi → `NOT_FOUND` |
| gallery-dl `HttpError: '401 Unauthorized'` | `PRIVATE_OR_LOGIN_REQUIRED` |

Bổ sung khi làm M3 (`src/extractor/mod.rs`, kiểm tra theo thứ tự): IG `empty media response` → `PRIVATE_OR_LOGIN_REQUIRED` (có thể là bài đã xoá); TikTok `Your IP address is blocked` và `HTTP Error 403` → `UPSTREAM_BLOCKED` (TikTok trả câu này cả với ID không tồn tại); `Requested post not available` / `HTTP Error 404` → `NOT_FOUND`; FB bài viết: yt-dlp lỗi rồi gallery-dl cũng lỗi → `NOT_FOUND` (đúng dòng `Cannot parse data` ở trên; FB trả `'500 Internal Server Error'` cho bài không tồn tại), trừ khi lỗi nói rõ cần đăng nhập / quá giờ / quá lớn. Bổ sung ở M9: yt-dlp `only available for registered users` → `PRIVATE_OR_LOGIN_REQUIRED` (trước đó rơi vào `INTERNAL` 500); với tuyến có fallback (bài FB, link TikTok không rõ loại), lỗi "cần đăng nhập" của yt-dlp **cũng thử gallery-dl**; cả hai lỗi → báo `PRIVATE_OR_LOGIN_REQUIRED` của yt-dlp. Mã HTTP luôn so kèm chữ (`error 403`, `403 forbidden`), không so số trần vì ID bài viết là chuỗi số dài. yt-dlp lỗi → exit 1; gallery-dl `-j` luôn exit 0 (lỗi nằm trong JSON `[-1, {...}]` hoặc dòng `[error]` ở stderr).

Lỗi ffmpeg khi ghép (stderr đã thay URL bằng host trước khi log): `403 Forbidden` / `401 Unauthorized` → `UPSTREAM_BLOCKED`; `404 Not Found` / `410 Gone` → `NOT_FOUND`; `Server returned …` / lỗi kết nối khác → `UPSTREAM_BLOCKED`; còn lại → `INTERNAL`.

Các mẫu chặn IP / rate limit sẽ thu thập trên VM **[P0-VM]**.

## 15. Triển khai & cập nhật tự động

**Hạ tầng**: Oracle Cloud Always Free, VM Ampere A1 (arm64), Ubuntu, Docker Compose: `app` + `caddy`.

**Image**: multi-stage Dockerfile — stage build Rust (`cargo build --release`) → stage runtime (Debian slim + Python + yt-dlp phiên bản ghim + ffmpeg). Build `linux/arm64` (và `amd64` để chạy local).

**Cập nhật yt-dlp — tự động** (GitHub Actions):

```mermaid
flowchart LR
    A[Cron hằng ngày<br/>hoặc bấm tay] --> B{yt-dlp có<br/>bản mới?}
    B -- không --> Z[Dừng]
    B -- có --> C[Cập nhật file ghim phiên bản<br/>build image arm64]
    C --> D[Test: unit + integration]
    D --> E[Push GHCR với tag mới]
    E --> F[SSH deploy lên VM]
    F --> G{Canary trên VM<br/>3 nền tảng}
    G -- đạt --> H[Giữ bản mới]
    G -- trượt --> I[Rollback tag cũ + báo động]
```

- Chỉ rebuild khi **thật sự có bản yt-dlp mới** (không rebuild vô ích mỗi ngày).
- Canary chạy **trên VM** chứ không trên runner GitHub (IP runner khác, có thể bị chặn khác).
- Có `workflow_dispatch` để chạy tay khi cần vá gấp (dùng bản nightly của yt-dlp).
- Code thay đổi → cùng pipeline (push lên `main`).

**Cấu hình (biến môi trường)**

| Biến | Mặc định | Ý nghĩa |
|---|---|---|
| `BIND_ADDR` | `0.0.0.0:8080` | |
| `PUBLIC_BASE_URL` | `http://localhost:8080` | Canonical, sitemap, ảnh OG. Phải là `http(s)://tên-miền` không có đường dẫn (sai → không khởi động); bản release còn trỏ máy local → `warn`. Production: `https://pastego.site` |
| `TOKEN_KEY`, `TOKEN_KEY_PREVIOUS` | — | Khoá mã hoá token (32 byte, base64) |
| `YTDLP_PATH` | `yt-dlp` | |
| `YTDLP_MAX_CONCURRENCY` | `4` | |
| `YTDLP_TIMEOUT_SECS` | `20` | |
| `EXTRACT_PROXY_URL` | rỗng | Proxy dân dụng cho bước phân tích (nếu cần) |
| `MAX_FILESIZE_MB` | `500` | |
| `MAX_DURATION_SECS` | `3600` | |
| `MAX_ZIP_MB` | `1000` | Tổng dung lượng tối đa một file ZIP |
| `FFMPEG_MAX_CONCURRENCY` | `4` | Số lượt ghép HD đồng thời |
| `RATE_LIMIT_RESOLVE_PER_MIN` | `10` | |
| `MAX_STREAMS_PER_IP` | `3` | |
| `CONTACT_EMAIL` | `contact@pastego.site` | Trang Liên hệ, Bản quyền, Quyền riêng tư, Điều khoản |
| `OPERATOR_NAME` | `PasteGo` | Tên bên vận hành / bên kiểm soát dữ liệu trên trang pháp lý |
| `TAKEDOWN_FILE` | rỗng | Danh sách gỡ (`nền-tảng:id` mỗi dòng) |
| `LOG_CLIENT_IP` | rỗng | `1` = ghi IP thật vào log. **Chỉ để debug**, không bao giờ trên server công khai |

## 16. Giám sát

- **Log** (`tracing`, JSON): nền tảng, loại link, mã kết quả, thời gian xử lý, host CDN; IP thay bằng mã băm có khoá, không link, không id bài, không token (§13). **Giữ tối đa 7 ngày** (trang Quyền riêng tư hứa; Phase 4 cấu hình xoay vòng log của Docker / journald cho đúng). Log truy cập của Caddy phải **tắt** (nó ghi IP thật + `/dl/<token>`).
- **Canary** mỗi giờ (cron trên VM): resolve + tải 1 MB đầu của link mẫu từng nền tảng → báo qua Telegram bot/email khi trượt 2 lần liên tiếp.
- **Chỉ số** (Phase 4+): tỉ lệ thành công theo nền tảng, p95 thời gian resolve, băng thông/ngày — đủ để biết khi nào cần scale.
- **Analytics**: Umami hoặc Plausible tự host (không cookie).
- **Uptime** từ bên ngoài: UptimeRobot (free) gọi `/healthz`.

## 17. Scale

Ước tính băng thông (giả định 2 lượt tải/người, ~20 MB/lượt):

| Người/ngày | Băng thông/tháng | Đáp ứng |
|---|---|---|
| 2.000 | ~2,4 TB | 1 VM Oracle free (giới hạn egress ~10 TB/tháng — cần kiểm tra) |
| 5.000 | ~6 TB | Vẫn trong giới hạn Oracle free |
| 20.000 | ~24 TB | Vượt free tier → cần phương án bên dưới |
| 50.000 | ~60 TB | |

**Số đo RAM ở Phase 1** (`scripts/load-test.sh`, bản release, máy local): 20 lượt `/dl` đồng thời file FB 83 MB × 3 vòng → RSS server đỉnh **15–16 MB** (client đọc hết tốc độ) và **35–38 MB** (client chỉ đọc 1 MB/s, CDN nhanh hơn client → server phải giữ dữ liệu chờ); không tăng dần qua các vòng. Chưa tính tiến trình yt-dlp (~70 MB/lượt phân tích) và ffmpeg (ghép HD, giới hạn bởi `FFMPEG_MAX_CONCURRENCY`) → giới hạn thực tế là **băng thông và số tiến trình con**, không phải RAM của server.

**Phương án khi vượt** (đánh giá lại lúc cần, giá phải kiểm tra lại):

1. **Thêm VPS trả phí có băng thông lớn kèm theo** (ví dụ các nhà cung cấp có gói ~20 TB/tháng giá rẻ) sau một load balancer — thiết kế stateless (§8) cho phép chạy nhiều instance mà không cần sửa code.
2. **Chế độ tải trực tiếp từ CDN cho IG/FB** — Phase 0 xác nhận CDN `*.fbcdn.net` không cần header và trả `Access-Control-Allow-Origin: *` → trình duyệt có thể `fetch()` thẳng từ CDN rồi lưu file với tên đúng (Blob + `<a download>`), **không tốn băng thông server**. TikTok video không làm được (cần `Referer` + cookie, CORS chỉ cho tiktok.com). Đánh đổi: Blob nằm trong RAM điện thoại → chỉ áp dụng cho file < ~200 MB; lớn hơn thì quay về stream qua server. Điều kiện tiên quyết: URL CDN **không gắn IP** của nơi trích xuất. **Đã đạt trên VM AWS** (2026-11-27, phase-0-summary §3.6): URL IG / FB lấy trên VM tải được từ máy nhà (URL TikTok video cũng không gắn IP, nhưng cần cookie + `Referer`, nên vẫn không tải thẳng từ trình duyệt được). Đây là đòn bẩy lớn nhất: IG + FB có thể chiếm phần lớn lưu lượng. Lưu ý: URL trỏ tới điểm CDN gần **máy chủ** (Singapore), không gần người dùng.
3. **Cache dùng chung** (Redis) khi có nhiều instance, để không phân tích lại cùng một link.
4. **Sidecar yt-dlp thường trực** để giảm CPU/RAM cho bước phân tích.

## 18. Rủi ro

| Rủi ro | Mức | Giảm thiểu |
|---|---|---|
| IP datacenter bị IG/FB chặn | **Trung bình** (trên AWS 2026-11-27: chỉ bài ảnh FB bị đòi đăng nhập, phase-0-summary §3.6) | Canary mỗi giờ (Phase 4); proxy dân dụng chỉ cho bước phân tích; server nhà; chạy lại kiểm tra khi đổi host |
| Nền tảng đổi API, yt-dlp hỏng | Cao | Tự cập nhật + canary + rollback; nightly khi cần gấp |
| Vượt băng thông free | Trung bình | Theo dõi chỉ số; §17 |
| Khiếu nại bản quyền / DMCA | Trung bình | Trang chính sách + email nhận yêu cầu; chặn URL theo danh sách gỡ |
| Khiếu nại nhãn hiệu | Trung bình | Không dùng nhãn hiệu trong tên miền/logo; tuyên bố không liên kết |
| Oracle thu hồi VM free | Thấp–TB | Docker hoá hoàn toàn; có thể dựng lại ở nơi khác trong < 1h |
| Bị lạm dụng (bot) | Trung bình | Rate limit, giới hạn stream, Turnstile khi cần |

## 19. Nhật ký quyết định

| # | Quyết định | Lý do | Phương án đã loại |
|---|---|---|---|
| ADR-1 | Rust (axum) + yt-dlp subprocess | Stream nhẹ RAM; học Rust; không tự bảo trì extractor | Tự viết extractor bằng Rust (bảo trì quá nặng); Python toàn bộ |
| ADR-2 | Token tự chứa, mã hoá | Không thể thành proxy mở; stateless để scale | Token chỉ chứa ID + cache (cần sticky session/Redis khi scale) |
| ADR-3 | Stream qua server | Tải thẳng về máy với tên file; TikTok cần header | Trả link CDN trực tiếp (mở video thay vì tải, 403 với TikTok) |
| ADR-4 | Không hỗ trợ nội dung private trên trang công khai | Rủi ro khoá tài khoản, xâm phạm quyền riêng tư | Cookies tài khoản bot; người dùng dán cookies |
| ADR-5 | SSR, không SPA | SEO, tốc độ mobile | React/Vue SPA |
| ADR-6 | Ngôn ngữ theo URL + hreflang | Google tự phục vụ đúng ngôn ngữ | Tự redirect theo `Accept-Language`/IP |
| ADR-7 | Oracle Always Free làm host chính | Không ngủ, băng thông lớn | Render free (ngủ, băng thông thấp) |
| ADR-8 | Thêm gallery-dl cho bài ảnh TikTok/FB; ảnh IG lấy qua yt-dlp | Phase 0: yt-dlp không hỗ trợ TikTok `/photo/`, FB post ảnh; gallery-dl bị 401 với IG | Tự viết parser ảnh (bảo trì nặng) |
| ADR-9 | Thumbnail nhúng thẳng từ CDN, `/thumb` chỉ dự phòng | Phase 0: CORP cho phép cross-origin ở cả 3 CDN | Luôn proxy thumbnail (tốn băng thông vô ích) |
| ADR-10 | HD ghép bằng ffmpeg trong MVP, mặc định vẫn h264 | Rẻ (0,4s, ~66 MB); người dùng muốn chất lượng cao | Chỉ progressive 720p |
| ADR-11 | "Tải tất cả" = ZIP + lưu cả loạt (Web Share / tải lần lượt) | ZIP chắc chắn chạy mọi nơi; lưu cả loạt tiện hơn, nhất là vào app Ảnh | Chỉ ZIP (phải giải nén); chỉ tải lần lượt (iOS xử lý kém) |
| ADR-12 | Kết quả do JS dựng từ JSON `/api/resolve` + `<template>` SSR (Phase 2) | API đã ổn định + có test; một đường đi duy nhất qua rate limit; vẫn SSR toàn bộ nội dung tĩnh (ADR-5) | Server render kết quả (phải tách logic resolve và rate limit cho nhiều route) |
| ADR-13 | `/api/resolve` và `/share` nhận **cả đoạn văn bản**, server tách link hợp lệ đầu tiên | Người dùng dán nguyên tin nhắn / app chia sẻ link kèm lời nhắn; một chỗ xử lý | Bắt người dùng tự cắt link; tách link bằng JS (hai nơi phải giữ giống nhau) |
| ADR-14 | CSP: CSS inline bằng hash, `img-src` sinh từ danh sách CDN | Không request CSS chặn render (Lighthouse) mà vẫn không cần `'unsafe-inline'`; không lệch danh sách host | `'unsafe-inline'`; file CSS ngoài; danh sách host viết tay |
| ADR-15 | Link tải là `<a href>` **không** thuộc tính `download` + trang lỗi HTML khi trình duyệt mở `/dl`, `/zip` (`Sec-Fetch-Mode: navigate`) | Thành công vẫn tải file (`Content-Disposition`); lỗi thì người dùng đọc được vì sao, thay vì "tải không thành công" hoặc JSON thô | Thuộc tính `download` (mất lý do lỗi); chỉ JSON |
| ADR-16 | "Lưu vào Ảnh" = tải vào bộ nhớ bằng `fetch` rồi **bấm lần 2** mới `navigator.share`, trên mọi máy; luôn chọn bản `universal`; ≤ 150 MB | iOS mất "lượt bấm" khi tải lâu; một luồng cho mọi máy dễ test; bản h264 xem được ở mọi app Ảnh | Gọi `share` ngay sau khi tải (hỏng trên iOS); lưu bản nét nhất (VP9/AV1 không xem được trên máy cũ) |
| ADR-17 | Service worker chỉ cache `/static` + trang offline, không chạm `/api`, `/dl`, `/zip`, `/share` | Đủ điều kiện cài PWA + offline; không rủi ro cho stream lớn và link có hạn | Cache trang chủ (bản cũ sau deploy); stream qua worker |
| ADR-18 | Trang tĩnh dựng một lần lúc khởi động + `ETag` yếu / `304`; cache HTML ở CDN để Phase 4 (Phase 3) | Nội dung không phụ thuộc request; askama đã rẻ nên lợi chính là `304` (không gửi lại thân) và chuẩn bị cho CDN | Dựng mỗi request không `ETag`; service worker trả trang cũ trước (trang cũ trỏ tới file JS đã xoá sau deploy) |
| ADR-19 | Danh sách gỡ là file văn bản, tra theo id của extractor, đọc lại khi đổi (Phase 3) | Ít yêu cầu, người vận hành sửa bằng tay; id duy nhất cho mọi cách viết link; không cần khởi động lại | Tra theo link (bỏ sót link rút gọn / shortcode); cơ sở dữ liệu; chỉ đọc lúc khởi động (phải khởi động lại, đứt lượt tải) |
| ADR-20 | IP trong log = sha256 có khoá ngẫu nhiên mỗi lần chạy (Phase 3) | Vẫn nhận ra một client trong một lần chạy; không lần ngược được (băm trần thì thử hết 2³² IPv4 được); khớp trang Quyền riêng tư | Ghi IP thật; băm không khoá; bỏ hẳn (mất khả năng thấy một client lạm dụng) |
