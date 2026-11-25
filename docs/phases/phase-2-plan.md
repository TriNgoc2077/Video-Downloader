# Phase 2 — Giao diện mobile-first + PWA · Kế hoạch

> Trạng thái: **Xong** (M10–M16 + M16b nút sáng/tối, [tóm tắt](phase-2-summary.md)). Đã thử trên S24, test WebKit qua; iPhone thật hoãn · Cách làm: (A) từng milestone + ghi chú học ([docs/learn-rust/phase-2/](../learn-rust/)), commit thẳng `master` (D16, D17)
> Dựa trên: [system-design.md](../system-design.md) v0.3 (§5.3, §6, §10–§14), [phase-1-summary.md](phase-1-summary.md) §6–§7
> Thiết kế giao diện (bố cục, màu, thành phần) làm cùng plugin **frontend design** khi triển khai; plan này chốt chức năng, kỹ thuật và tiêu chí.

## 1. Mục tiêu và phạm vi

Người dùng mở trang trên **điện thoại**, dán link — **hoặc dán nguyên tin nhắn có link**, hoặc chia sẻ từ app IG/FB/TikTok — xem preview, chọn chất lượng và **lưu được file về máy**: vào thư mục Tải xuống, hoặc thẳng vào app **Ảnh / Thư viện**. Trang cài được thành **PWA**. Phase này chạy local; deploy thật để Phase 4.

**Có trong Phase 2**

- Khung trang render phía server (SSR, D6): layout chung, CSS + JS tĩnh gói trong binary, header bảo mật (CSP…), trang 404 HTML.
- **Trang chủ** `/`: ô nhập, nút **Dán**, nút **Tải**, phần giới thiệu "3 bước", các trạng thái *đang phân tích / lỗi / kết quả*.
- **Dán nguyên tin nhắn**: server tự tách link đầu tiên của IG/FB/TikTok trong đoạn văn bản ("xem này https://vt.tiktok.com/ZS…/ hài quá"), người dùng không phải tự cắt link. Có **hướng dẫn trên web**: chữ gợi ý ở ô nhập, mẹo ngay dưới ô nhập, một bước trong "3 bước", một mục trong trang hướng dẫn cài đặt (FAQ Phase 3 nhắc lại).
- **Kết quả**: preview **chỉ thumbnail + thời lượng** (không phát video), tiêu đề, tác giả; lựa chọn chất lượng (mặc định h264, HD ghép kèm cảnh báo tương thích); bài nhiều media dạng lưới; nhạc nền slideshow TikTok.
- **Tải**: từng file (`/dl`), **"Lưu vào Ảnh"** (Web Share) cho một file, **"Tải tất cả (N)"**: lưu cả loạt / tải lần lượt / ZIP (system-design §5.3).
- **Lỗi rõ ràng** bằng tiếng Việt cho mọi mã §14, đếm ngược khi `429`, tự làm mới link khi `410`.
- **PWA**: `manifest.webmanifest`, icon, service worker (chỉ tài nguyên tĩnh + trang offline), **Share Target** `/share`, trang **hướng dẫn cài đặt** `/huong-dan-cai-dat` (Android / iOS).
- Phần backend phát sinh: `extract_url` (tách link từ văn bản) dùng cho `/api/resolve` và `/share`; route `/share`; trả lỗi dạng HTML cho `/dl`, `/zip` khi trình duyệt mở trực tiếp (M12).

**Không có (để phase sau)**

- Landing page theo nền tảng (`/tai-video-tiktok`…), FAQ, trang pháp lý, meta tối ưu từ khoá, OG, sitemap, robots → **Phase 3** (layout Phase 2 phải dùng lại được cho các trang này).
- Tiếng Anh, file `locales/`, banner gợi ý ngôn ngữ → **Phase 5**.
- Analytics, Docker, Caddy, tên miền → Phase 4.
- Phát thử video, chọn một phần trong bài nhiều media để tải, lịch sử tải (non-goal).

## 2. Điều kiện hoàn thành

PLAN.md: *tải trọn vẹn trên Android Chrome + iPhone Safari; cài được PWA trên cả hai; Lighthouse mobile ≥ 95.* Hiện **chưa có iPhone để thử** → phần iPhone kiểm bằng giả lập WebKit, kiểm tra tay **hoãn** đến khi có máy (ghi vào tồn đọng).

| # | Điều kiện | Cách kiểm chứng |
|---|---|---|
| E1 | **Android** (Samsung S24 Ultra, Android 17, Chrome): 6 link mẫu → tải được video thường, HD ghép, ảnh, mp3, ZIP; file mở được trong Thư viện / app Tệp; "Lưu vào Ảnh" 1 file + cả loạt vào Thư viện | Checklist §5.5 — **bạn chạy trên máy** |
| E2 | **iPhone (giả lập)**: kịch bản chính chạy xanh trên **WebKit giả lập iPhone** (phân tích, hiển thị, tải, luồng 2 bước "Lưu vào Ảnh" với Web Share giả lập, bỏ HD ghép khỏi lưu cả loạt) | Test giao diện §5.2. Thử tay trên iPhone thật: **hoãn** |
| E3 | **PWA** cài được trên Android; chia sẻ link từ app IG / TikTok / FB → PWA mở và tự phân tích; mất mạng → trang offline. iOS ("Thêm vào MH chính"): chỉ kiểm manifest + `apple-touch-icon` đúng chuẩn | Checklist §5.5 + DevTools (Application) |
| E4 | **Lighthouse mobile ≥ 95** cho cả 4 nhóm Performance, Accessibility, Best Practices, SEO trên `/` và `/huong-dan-cai-dat` (trung vị 3 lần đo) | `scripts/lighthouse.sh` (Chrome local + `npx lighthouse`) |
| E5 | Mọi mã lỗi §14 có trạng thái giao diện đúng: link sai, không có link trong tin nhắn, nền tảng không hỗ trợ, riêng tư, không tìm thấy, `429` (đếm ngược `Retry-After`), `410` (tự làm mới link, kể cả giữa lúc "lưu cả loạt"), mất mạng, quá thời gian | Test giao diện với API giả (§5.2) + thử bằng Claude in Chrome |
| E6 | **An toàn**: không vi phạm CSP nào trong console; tiêu đề / tin nhắn chứa `<script>`, `<img onerror>` hiển thị như chữ thường; service worker **không** chặn `/api/`, `/dl/`, `/zip/`, `/share` | Test Rust (escape, header) + test giao diện + đọc console qua Claude in Chrome |
| E7 | **Nhẹ**: trang chủ ≤ 60 KB truyền tải (HTML + CSS + JS, đã nén), không web font, không thư viện JS ngoài | `scripts/lighthouse.sh` in tổng dung lượng |
| E8 | Chất lượng code: `cargo fmt --check`, `cargo clippy --all-targets -D warnings`, `cargo test` xanh; JS qua `node --check`; test giao diện (`tests/ui/`) xanh | Lệnh |
| E9 | Có tài liệu tóm tắt | `docs/phases/phase-2-summary.md` |

> Ai làm gì: **E1, E3 (phần máy thật)** cần S24 Ultra của bạn — mình chuẩn bị script đưa server ra HTTPS (§5.5) và checklist, bạn chạy và báo kết quả. Phần còn lại mình tự chạy: test tự động, Lighthouse, và **Claude in Chrome** để thử tay / debug trên Chrome máy tính (giả lập điện thoại, đọc console, xem request).

## 3. Cấu trúc dự án (phần thêm mới)

```
video-downloader/
├─ templates/                      # askama (biên dịch cùng binary, có kiểm tra kiểu); chữ tiếng Việt viết thẳng ở đây
│  ├─ base.html                    # <head> (title, description), CSS inline, header, footer, <script defer>
│  ├─ home.html                    # trang chủ + các <template> cho thẻ kết quả (JS nhân bản)
│  ├─ install.html                 # /huong-dan-cai-dat
│  ├─ offline.html                 # trang service worker trả khi mất mạng
│  └─ error.html                   # 404 HTML + lỗi khi mở thẳng /dl, /zip bằng trình duyệt
├─ static/                         # gói vào binary lúc build
│  ├─ app.css                      # một file, inline vào <style> (không request chặn render)
│  ├─ app.js                       # phân tích, hiển thị kết quả, tải, lỗi
│  ├─ save.js                      # "Lưu vào Ảnh" + "Tải tất cả" (chỉ tải khi cần — import động)
│  ├─ install.js                   # trang hướng dẫn cài: nhận diện máy, beforeinstallprompt
│  ├─ sw.js                        # phục vụ ở /sw.js (scope "/"), không hash tên
│  ├─ manifest.webmanifest         # phục vụ ở /manifest.webmanifest
│  └─ icons/ icon.svg → 192, 512, maskable-512, apple-touch-180 (.png)
├─ src/
│  ├─ routes/pages.rs              # handler trang + /share
│  ├─ assets.rs                    # bảng tài nguyên tĩnh: bytes, Content-Type, hash → /static/app.<hash>.js
│  ├─ security.rs                  # dựng header CSP (img-src lấy từ danh sách CDN của src/stream/mod.rs), Referrer-Policy…
│  └─ platform.rs                  # + extract_url(text) — tách URL đầu tiên trong văn bản
├─ scripts/
│  ├─ make-icons.sh                # icon.svg → PNG các cỡ bằng `magick`
│  ├─ lighthouse.sh                # chạy server release + lighthouse mobile 3 lần, in điểm + dung lượng
│  └─ phone-tunnel.sh              # server + cloudflared → URL https tạm cho điện thoại (§5.5)
├─ tests/
│  ├─ pages_test.rs                # trang 200, header, escape, /share, 404 HTML vs JSON, nén
│  └─ ui/                          # Playwright (Chromium giả lập Android + WebKit giả lập iPhone), API giả
└─ docs/learn-rust/phase-2/        # m10-….md … m16-….md
```

**Thư viện mới**: `askama 0.16` (template), `tower-http 0.7` (chỉ lớp nén cho trang/tài nguyên tĩnh), `sha2` (hash CSS cho CSP + tên file tài nguyên). Không cần `rust-embed`: tài nguyên ít, dùng `include_bytes!`. Dev: Playwright trong `tests/ui/package.json` (không ảnh hưởng binary).

## 4. Các bước (milestone)

Đánh số tiếp từ Phase 1: **M10–M16**. Mỗi bước kết thúc ở trạng thái **build + test xanh**, là **1 commit**, có **1 bài ghi chú** trong `docs/learn-rust/phase-2/` và dừng để bạn xem trước khi sang bước tiếp.

### M10 — Khung trang SSR & tài nguyên tĩnh
- askama: `base.html` (layout chung, `lang="vi"`, viewport, `theme-color`, chỗ cho meta Phase 3), `error.html`. Mỗi trang đã có **`<title>` + `<meta name="description">` thật** (Lighthouse SEO kiểm 2 thẻ này — thiếu là E4 trượt); meta tối ưu theo từ khoá, OG, sitemap, robots vẫn để Phase 3.
- **Chữ giao diện**: tiếng Việt viết thẳng trong template; các câu JS cần dùng (trạng thái, tiến độ…) gom vào một khối `<script type="application/json">` trong trang → JS không chứa chữ cứng, Phase 5 tách ra `locales/` dễ.
- `assets.rs`: gói `static/*` bằng `include_bytes!`; tên phục vụ có hash nội dung (`/static/app.3f9a1c.js`) → `Cache-Control: public, max-age=31536000, immutable`; `sw.js` và manifest **không** hash, `Cache-Control: no-cache`.
- CSS: một file `app.css`, nhúng thẳng vào `<style>` của mọi trang (mục tiêu ≤ 12 KB). Mobile-first, font hệ thống. **Màu: tông tím + xanh dương**, pha màu sáng làm điểm nhấn khi cần (bảng màu cụ thể làm cùng plugin frontend design); biến màu CSS + **chế độ tối tự động** (`prefers-color-scheme`), `prefers-reduced-motion`; tương phản đạt WCAG AA ở cả hai chế độ.
- `security.rs` — header cho mọi trang HTML:
  - `Content-Security-Policy: default-src 'self'; script-src 'self'; style-src 'sha256-<hash app.css>'; img-src 'self' data: blob: https://*.fbcdn.net https://*.cdninstagram.com https://*.tiktokcdn.com …; connect-src 'self'; media-src 'self' blob:; worker-src 'self'; manifest-src 'self'; object-src 'none'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'`
  - **Sửa so với §13**: `img-src 'self' data:` không đủ vì thumbnail nhúng thẳng từ CDN (§6). Danh sách host ảnh **dựng từ cùng danh sách CDN** trong `src/stream/mod.rs` (một nguồn duy nhất). CSS inline được phép bằng **hash** (tính lúc khởi động), không dùng `'unsafe-inline'`.
  - Hệ quả của CSP hash: **cấm thuộc tính `style="…"`** trong template và `setAttribute('style', …)` trong JS (hash không phủ thuộc tính style → bị chặn âm thầm + trừ điểm Best Practices). Dùng class, `<progress>`, hoặc `el.style.x = …` (CSSOM, CSP cho phép).
  - `Referrer-Policy: no-referrer` (thumbnail CDN không nhận Referer lạ), `X-Content-Type-Options: nosniff`, `Permissions-Policy` tắt camera/mic/vị trí.
- **Nén**: lớp `CompressionLayer` (gzip/br) **chỉ** bọc router trang + `/static`, **không bao giờ** bọc `/dl`, `/zip` (hỏng `Range`/`Content-Length`, xem `src/lib.rs`). Phase 4 Caddy có thể làm thay.
- Fallback: đường dẫn lạ → **404 HTML**; riêng `/api/*`, `/dl/*`, `/zip/*` giữ lỗi JSON như cũ.
- *Khi làm (M10):*
  - *Thiết kế chốt cùng plugin frontend design:*
    - *Ô dán viền đậm, phía sau là mảng gradient tím → xanh dương đổ lệch; đây là điểm nhấn duy nhất của trang.*
    - *Bút dạ quang vàng đánh dấu link trong tin nhắn mẫu, dùng lại ở dòng "Đã lấy link" (M11/M12).*
    - *Nút chính "**Lấy video**" (đổi từ "Tải") dùng gradient + glow; tiêu đề chữ gradient.*
    - *Biến màu: `static/app.css` `:root` (sáng) và `prefers-color-scheme: dark`.*
  - *Tương phản chữ trên gradient (Lighthouse không đo được trên `background-image`, phải tự tính): chữ trắng trên các điểm màu sáng `#6a2bf0` 6,4:1 · `#3d4bf5` 5,8:1 · `#1a6fe0` 4,8:1 (điểm cuối sẫm lại từ `#1c7cf2`, vốn chỉ 4,0:1); tối: chữ `#110e26` trên `#74b0ff` 8,5:1. Đổi gradient thì tính lại.*
  - *Hiệu ứng chỉ dùng `transform`/`opacity` hoặc gradient tĩnh; không `filter: blur`/`backdrop-filter`; tắt hết khi `prefers-reduced-motion`.*
  - *`static/icons/icon.svg` (logo) làm sớm để làm favicon; PNG các cỡ vẫn ở M14.*
  - *Ô nhập + nút đã có trong HTML nhưng chưa có logic (M11). Khối chữ JSON cho JS chuyển sang M11 (lúc đó mới có câu cần dùng).*
  - *Tài nguyên không hash (`sw.js`, manifest) làm ở M14. Link "Cài lên điện thoại" ở header để M15, khi trang đó tồn tại.*
  - *Dung lượng: trang chủ khoảng 11 KB, nén brotli còn khoảng 4,3 KB.*
- ✅ Test: `/` 200 `text/html; charset=utf-8`; CSP có hash khớp CSS thật; `/static/app.<hash>.js` 200 + `immutable`, hash sai → 404; `/khong-co` → 404 HTML, `/api/khong-co` → 404 JSON; trang nén được, `/dl` không bị nén.

### M11 — Trang chủ + luồng phân tích + dán nguyên tin nhắn
- `home.html`: ô nhập nhiều dòng tự giãn (tin nhắn có thể dài), `autocomplete="off"`, `enterkeyhint="go"`; chữ gợi ý "Dán link hoặc cả tin nhắn có link"; nút **Dán** (`navigator.clipboard.readText()`, ẩn khi trình duyệt không hỗ trợ); nút **Tải**; vùng trạng thái `aria-live`.
- **Tách link từ tin nhắn** — `platform::extract_url(text)`:
  - Tìm các chuỗi dạng URL trong văn bản (kể cả thiếu `https://`, ví dụ `vt.tiktok.com/ZS…`), lấy **URL đầu tiên thuộc whitelist**; bỏ dấu câu / ngoặc / emoji dính cuối; văn bản chỉ là một URL thì giữ nguyên hành vi cũ.
  - Hàm thuần, unit test dạng bảng ≥ 25 ca (link giữa câu tiếng Việt, nhiều link — link lạ đứng trước, link trong ngoặc, có xuống dòng, không có link, link ngoài whitelist, chuỗi quá dài).
  - Dùng ở **`/api/resolve`** (`extract_url` → `normalize`, cùng một lượt rate limit) và `/share` (M14). Không thấy link hợp lệ → `INVALID_URL` với câu "Không tìm thấy link Instagram, Facebook hoặc TikTok trong nội dung đã dán."
  - Giới hạn độ dài: `MAX_INPUT_LEN` (2048) đang áp cho URL; với tin nhắn nâng lên ~3 KB (vẫn dưới giới hạn body 4 KB) — đo vài caption thật lúc làm rồi chốt số.
  - Response `/api/resolve` thêm trường `url` = link **đã tách + chuẩn hoá** → giao diện hiện "Đã lấy link: …" để người dùng thấy đúng link được dùng (quan trọng khi tin nhắn có nhiều link).
- **Hướng dẫn trên web**: mẹo dưới ô nhập ("Dán nguyên tin nhắn cũng được — PasteGo tự tìm link" + ví dụ `xem này https://vt.tiktok.com/… hài quá`), bước 1 của "3 bước" nói rõ điều này; mục tương ứng trong trang hướng dẫn (M15).
- `app.js`:
  - Kiểm tra nhanh phía máy (rỗng; không chứa tên miền nào của 3 nền tảng) để **không tốn lượt rate limit** cho dữ liệu rác — chỉ kiểm có/không, việc tách thật do server làm (một nguồn duy nhất).
  - `fetch('/api/resolve')` với `AbortController` (huỷ sau 40 s, hoặc khi gửi nội dung mới); trạng thái "Đang phân tích…" có khung xương (skeleton) giữ chỗ để không nhảy layout (CLS).
  - Lỗi: hiển thị thẳng `error.message` từ API (đã tiếng Việt, §14) + hành động phù hợp: `429` → đếm ngược theo `Retry-After`, nút tự bật lại; mất mạng → "Không có kết nối"; `5xx` → nút "Thử lại".
  - **Quy tắc an toàn**: dữ liệu từ API chỉ được gán bằng `textContent` / thuộc tính, **không bao giờ** `innerHTML`.
- Không có JS: `<noscript>` báo cần bật JavaScript (SEO không ảnh hưởng vì nội dung tĩnh vẫn SSR).
- *Khi làm (M11) — quyết định (advisor quá tải lượt này, tự chốt theo plan):*
  - *Mã lỗi riêng `NO_LINK_FOUND` (400) thay cho `INVALID_URL`, vì mỗi mã chỉ có một câu thông báo. Văn bản có khoảng trắng được coi là tin nhắn (`"not a link"` giờ trả `NO_LINK_FOUND`); văn bản một chữ giữ lỗi cũ của `normalize`.*
  - *Giới hạn: ô nhập `maxlength=4000` ký tự; body `/api/resolve` 4 KB → **16 KB**; server chỉ tìm trong **12 KB đầu** (`MAX_MESSAGE_LEN`), phần sau bỏ qua.*
  - *Trường `url` = link **trong tin nhắn** đã chuẩn hoá, **chưa** mở link rút gọn, để khớp với những gì người dùng thấy trong tin nhắn. `ShortLinkCache::resolve(&str)` đổi thành `expand(NormalizedUrl)`.*
  - *Dán (bàn phím / giữ ô nhập / nút Dán) là **tự phân tích luôn** nếu có tên miền của 3 nền tảng. Enter để gửi, Shift+Enter để xuống dòng. Nút Dán ẩn khi trình duyệt không có `clipboard.readText`.*
  - *Ô nhập không có `name`, form dùng `GET /`: không có JS thì bấm gửi chỉ tải lại trang, nội dung tin nhắn không lọt vào URL.*
  - *Tác giả hiển thị nguyên văn (TikTok là username, Facebook là tên trang): không tự thêm `@`. Mẹo "dán nguyên tin nhắn" ẩn khi đã có kết quả.*
  - *Playwright `1.65.0` trong `tests/ui/` (3 project: `android` = Galaxy S24, `iphone` = iPhone 15/WebKit, `desktop`). Máy dev thiếu thư viện hệ thống cho WebKit → cần `sudo npx playwright install-deps webkit` một lần; tới lúc đó chạy `--project=android --project=desktop`. Đã cài (2026-11-25); project `iphone` chặn service worker để API giả hoạt động (M16b).*
- ✅ Test: `extract_url` (bảng); `api_test` thêm ca tin nhắn có link → 200 + `url` đúng, tin nhắn không link → 400; trang chủ chứa đủ `<template>`; thử 6 link mẫu + vài tin nhắn mẫu bằng Claude in Chrome (giả lập mobile).

### M12 — Kết quả & tải từng file
- Thẻ kết quả (nhân bản từ `<template>`): thumbnail `<img referrerpolicy="no-referrer" loading="lazy">` với tỉ lệ khung cố định (chống CLS), **thời lượng** đè lên góc thumbnail, nhãn loại (video / ảnh / nhạc), tiêu đề, tác giả. Không phát video.
- Lựa chọn chất lượng: `formats[0]` là **nút chính** "Tải video (HD)"; các lựa chọn khác trong "Chất lượng khác". `compat: "limited"` → ghi chú nhỏ "có thể không xem được trên một số máy (iPhone đời cũ)". Hiện dung lượng khi có `filesize`.
- Bài nhiều media: lưới 2–3 cột, mỗi ô có nút tải riêng; nhạc nền TikTok → "Tải nhạc (MP3)".
- **Link tải hết hạn / lỗi khi bấm** (`<a href="/dl/…">` gặp 410/429/413/503 thì điện thoại mở ra trang JSON thô). Kết hợp 2 lớp:
  1. **Phía JS**: nhớ thời điểm nhận kết quả; bấm tải khi đã quá `expires_in − 5 phút` → gọi lại `/api/resolve` rồi mới tải bằng link mới. Lúc này cache 10 phút đã hết → đây là **một lượt phân tích đầy đủ** (2–4 s, tốn 1 lượt rate limit) → hiện "Đang làm mới link…" trước khi bắt đầu tải.
  2. **Phía server**: `/dl`, `/zip` khi trình duyệt mở trực tiếp (`Sec-Fetch-Mode: navigate` hoặc `Accept` có `text/html`) và gặp lỗi → trả **trang lỗi HTML** tiếng Việt (cùng mã HTTP) với nút "Quay lại trang chủ"; `fetch()` vẫn nhận JSON như cũ.
  - Kiểm chứng trên S24 ở M16: `<a>` có/không thuộc tính `download` xử lý mã lỗi ra sao trên Chrome Android → giữ cách cho kết quả tốt nhất.
- *Khi làm (M12) — quyết định (tự chốt theo plan, advisor quá tải):*
  - *Link tải là `<a href>` **không** có thuộc tính `download`: thành công vẫn tải file (`Content-Disposition: attachment`), lỗi thì trình duyệt hiện trang lỗi HTML thay vì báo "tải không thành công". Kiểm lại trên S24 ở M16.*
  - *`AppError` gắn `ErrorCode` vào **extensions** của response; middleware `html_errors_for_browsers` (bọc ngoài `limit_streams`) đổi lỗi thành trang HTML khi `Sec-Fetch-Mode: navigate`, hoặc khi không có header đó mà `Accept` có `text/html`. Giữ `Retry-After`.*
  - *Nút chính = `formats[0]`: "Tải video {label} (size)". Ghi chú "không có tiếng" khi video `has_audio: false`. Thời lượng chỉ hiện khi bài có đúng 1 video.*
  - *Khung thumbnail `3:4` + `object-fit: cover` cho mọi nền tảng (không biết trước tỉ lệ thật); ảnh lỗi → gỡ `<img>`, hiện nền gradient. Lưới: 2 cột khi có 2 ảnh, 3 cột từ 3 ảnh (desktop 4).*
  - *Làm mới link: bấm tải khi đã quá `expires_in − 5 phút` → phân tích lại **đúng văn bản đã dán**, vẽ lại thẻ, bấm lại đúng lựa chọn cũ (khoá `data-dl="<item>:<format>"`).*
- ✅ Test: `/dl/<token-sai>` với `Accept: text/html` → 400 HTML, không `Accept` → 400 JSON (giữ nguyên test Phase 1); hiển thị đúng với 6 response mẫu (fixture JSON của `/api/resolve`).

### M13 — "Lưu vào Ảnh" & "Tải tất cả"
- `save.js` (tải động khi người dùng bấm lần đầu — trang chủ không phải tải phần này; tên file có hash nên đường dẫn cho `import()` lấy từ khối cấu hình JSON server chèn vào trang, không viết cứng):
  - **Lưu vào Ảnh (1 file)**: `fetch('/dl/…')` → đọc dần bằng `ReadableStream` để có **thanh tiến độ** (biết % khi có `Content-Length`; bản HD ghép không có → thanh chạy không xác định + số MB đã tải) → `File` → `navigator.canShare({ files })` → **bấm lần 2** "Lưu vào Ảnh" → `navigator.share`. (iOS chỉ cho `share` ngay sau một lần bấm, §5.3; làm 2 bước trên mọi máy cho thống nhất.) Trình duyệt không hỗ trợ chia sẻ file → ẩn nút này.
  - **Tải tất cả (N)** mở bảng lựa chọn (bottom sheet), mặc định theo thiết bị: điện thoại có `canShare` → *Lưu vào Ảnh / Thư viện*; máy tính → *Tải lần lượt*; luôn có *ZIP*.
    - *Lưu cả loạt*: tải **tuần tự** (1 file một lúc — an toàn với `MAX_STREAMS_PER_IP` = 3), tiến độ "Đang chuẩn bị 12/29…", nút **Huỷ** (`AbortController`). Tổng vượt **150 MB** (đếm byte khi tải) → dừng, đề xuất ZIP. Trên iOS bỏ bản HD ghép (VP9/AV1), dùng bản h264.
    - *Tải lần lượt*: kích hoạt từng link cách nhau ~400 ms (Chrome hỏi "cho phép tải nhiều file" lần đầu).
    - *ZIP*: link `zip_url` (chỉ có khi ≥ 2 file).
  - Giữa chừng gặp `410` → phân tích lại một lần (lượt phân tích đầy đủ, hiện "Đang làm mới link…"), ghép file theo `index`, **tiếp tục** từ file đang dở; `429 TOO_MANY_DOWNLOADS` → chờ theo `Retry-After` rồi thử lại (tối đa 3 lần).
- *Khi làm (M13) — quyết định (tự chốt theo plan):*
  - *Đường dẫn `save.js` đi qua khối `<script type="application/json" id="pg-config">`, dựng bằng `serde_json` + `script_json()` (đổi mọi `<` thành `<`).*
  - *"Lưu vào Ảnh" luôn chọn bản `compat: universal` đầu tiên (h264), trên mọi máy, không riêng iOS. Nhạc (MP3) không vào Ảnh: "Lưu cả loạt" bỏ qua nhạc nền, "Tải lần lượt" thì có.*
  - *Ngân sách 150 MB dùng chung cho cả loạt (và cho 1 file). `429`: thử lại tối đa 3 lần theo `Retry-After`. `410`: làm mới link **tại chỗ** (thay `href` trong thẻ, không vẽ lại), chỉ 1 lần, rồi tải tiếp từ file đang dở.*
  - *Thẻ nhiều file: nút "Tải tất cả (N file)" thay cho link ZIP; ZIP thành một lựa chọn trong bảng (`<dialog>`). Lựa chọn gợi ý: Ảnh khi `canShare` + màn hình cảm ứng (`pointer: coarse`), còn lại là "Tải lần lượt".*
  - *`app.css` lên ~15 KB (mục tiêu M10 là ≤ 12 KB) vì thêm thẻ kết quả + bảng chọn. Nén còn ~4 KB, vẫn rất xa giới hạn E7 (60 KB): chấp nhận, không thêm bước minify.*
- ✅ Test giao diện (API giả): vượt 150 MB, 410 giữa chừng, 429, huỷ, nhánh iOS bỏ HD (WebKit); thử Chrome máy tính bằng Claude in Chrome.

### M14 — PWA: manifest, icon, service worker, Share Target
- `icon.svg` (logo PasteGo, tím + xanh dương) → `scripts/make-icons.sh` xuất 192, 512, maskable 512 (vùng an toàn 80%), `apple-touch-icon` 180. PNG được commit (build không cần ImageMagick).
- `manifest.webmanifest`: `name` "PasteGo", `short_name`, `lang: "vi"`, `start_url: "/?source=pwa"`, `display: "standalone"`, `theme_color` / `background_color`, icon, `share_target: { action: "/share", method: "GET", params: { url: "url", text: "text", title: "title" } }`.
- `sw.js`:
  - Lúc cài: cache trang offline + tài nguyên tĩnh có hash (danh sách do server chèn vào `sw.js` lúc phục vụ, kèm số phiên bản = hash build) → **bản mới tự thay bản cũ**, cache cũ bị xoá ở `activate`.
  - `fetch`: chỉ xử lý **GET cùng origin**; `/static/*` → cache trước; điều hướng trang → mạng trước, mất mạng → `offline.html`. **Bỏ qua hoàn toàn** `/api/`, `/dl/`, `/zip/`, `/share` (không gọi `respondWith`) để không làm hỏng stream file lớn.
- `GET /share?url=&text=&title=`: ghép `url` + `text` + `title` rồi chạy `extract_url` (app IG/TikTok hay để link trong `text`, kèm lời nhắn) → render trang chủ với link **điền sẵn** + cờ tự phân tích → JS gọi `/api/resolve` như bình thường (**qua rate limit**; `/share` không tự phân tích ở server). Không tìm thấy link → trang chủ + "Không tìm thấy link trong nội dung chia sẻ". Giá trị điền sẵn được askama escape.
- *Khi làm (M14) — quyết định (tự chốt theo plan):*
  - *Icon vẽ bằng Chrome headless trong `make-icons.sh`: bộ vẽ SVG của ImageMagick bỏ gradient và nét (ra icon đen). `maskable.svg` riêng (nền tràn viền, logo trong vùng an toàn 80%), dùng cho cả `apple-touch-icon` (đã phủ nền `#6a2bf0`).*
  - *Manifest và `sw.js` được tạo lúc khởi động (`LazyLock`) từ tên file có hash; `theme_color #6a2bf0`, `background_color #f5f4fe`, `id "/"`. Version của worker = hash(CSS + tên mọi file tĩnh). Precache: `/offline`, `app.js`, `icon.svg`; `skipWaiting` + `clients.claim`.*
  - *Trang offline là route `/offline` (noindex) thay vì file tĩnh, để dùng chung layout + CSS (CSP hash vẫn khớp vì cache giữ cả header).*
  - *`/share`: đọc query bằng `RawQuery` + `form_urlencoded` (query hỏng vẫn ra trang), ghép `url`, `text`, `title` rồi `extract_url`. Thấy link thì điền **link đã chuẩn hoá** + `data-autostart`; không thấy thì thông báo, không điền lại văn bản. Trang `/share` là `noindex`; JS xoá query khỏi thanh địa chỉ.*
- ✅ Test: manifest / `sw.js` đúng `Content-Type` + `Cache-Control`; `/share?text=xem này <script>… https://vt.tiktok.com/x hài quá` → điền đúng URL, không lọt HTML; DevTools (qua Claude in Chrome): manifest hợp lệ, SW đăng ký được, offline trả trang offline, request `/dl` không đi qua SW.

### M15 — Trang hướng dẫn cài đặt + hoàn thiện
- `/huong-dan-cai-dat` (SSR, cả hai hướng dẫn đều có trong HTML cho SEO; `install.js` chỉ mở sẵn phần đúng thiết bị):
  - **Android**: nút "Cài đặt" dùng `beforeinstallprompt` (ẩn khi không có sự kiện / đã cài); hướng dẫn tay (menu ⋮ → "Cài đặt ứng dụng" / "Thêm vào màn hình chính" trên Samsung Internet); dùng "Chia sẻ → PasteGo" từ app IG/TikTok/FB.
  - **iPhone**: Safari → Chia sẻ → "Thêm vào MH chính"; dùng nút **Dán**; "Lưu vào Ảnh" vs file vào app **Tệp** và cách chuyển Tệp → Ảnh. (Viết theo tài liệu Apple; chưa kiểm trên máy thật.)
  - Mục **"Dán nguyên tin nhắn"**: bấm "Sao chép liên kết" hoặc copy cả tin nhắn bạn bè gửi → dán vào PasteGo, không cần cắt link.
  - Hình minh hoạ: SVG tự vẽ đơn giản (nhẹ, không lỗi thời theo phiên bản OS); ảnh chụp màn hình thật bổ sung sau nếu cần.
  - Đang chạy dạng PWA (`display-mode: standalone`) → hiện "Bạn đã cài PasteGo".
- Trang chủ: một dòng gợi ý nhỏ "Cài PasteGo lên màn hình chính" → trang hướng dẫn (ẩn khi đã cài).
- Rà soát: accessibility (nhãn, thứ tự focus, tương phản cả chế độ tối, vùng chạm ≥ 48 px), CLS khi kết quả hiện ra, dung lượng JS/CSS.
- `/robots.txt` lúc này rơi vào 404 HTML (robots thật làm ở Phase 3) → đo Lighthouse xác nhận không bị trừ điểm SEO; nếu bị thì thêm tạm `robots.txt` tối thiểu (cho phép tất cả, chặn `/api/`, `/dl/`, `/zip/`, `/share`).
- `scripts/lighthouse.sh`: build release, chạy server, `npx lighthouse` mobile 3 lần cho mỗi trang, in trung vị 4 nhóm + tổng dung lượng → đạt E4, E7.
- *Khi làm (M15) — kết quả và quyết định:*
  - *Lighthouse 13.6.0 (ghim trong `tests/ui`), mobile, trung vị 3 lần: `/` = 100 / 100 / 100 / 100, truyền tải 27,4 KB; `/huong-dan-cai-dat` = 99 / 100 / 100 / 100, 26,9 KB → **E4, E7 đạt**. Accessibility ở chế độ tối (`--force-dark-mode`): 100 cho `/`, `/huong-dan-cai-dat`, `/offline`.*
  - *`/robots.txt` vẫn là 404: Lighthouse coi là "không có robots.txt", SEO vẫn 100 → chưa thêm file, để Phase 3.*
  - *Nút Dán có sẵn trong HTML, chỉ ẩn khi trình duyệt không có `clipboard.readText` (trước là ẩn rồi mới hiện → CLS). Vùng chạm nhỏ nâng lên 48 px.*
  - *Hai hướng dẫn trong `<details>` (Android mở sẵn); `install.js` mở và đưa phần iPhone lên đầu khi là iPhone/iPad. Link "Cài lên điện thoại" ở header + gợi ý ở trang chủ ẩn khi đang chạy như app (`@media (display-mode: standalone)`, chỉ CSS).*
  - *Hướng dẫn iPhone viết theo tài liệu Apple, **chưa kiểm trên máy thật** (tồn đọng).*
- ✅ E4, E7 đạt; test trang hướng dẫn 200 + có cả 2 phần + mục "dán nguyên tin nhắn".

### M16 — Thử trên S24 Ultra + tóm tắt
- `scripts/phone-tunnel.sh`: server release (`TOKEN_KEY` cố định để khởi động lại không hỏng link) + `cloudflared tunnel --url http://127.0.0.1:8080` → URL `https://….trycloudflare.com` tạm thời (§5.5).
- Bạn chạy checklist §5.5 trên S24 Ultra → mình sửa lỗi phát hiện (sửa nhỏ gộp vào commit này; sửa lớn tách commit riêng). Khi cần, bạn mô tả / gửi ảnh chụp, mình tái hiện bằng Claude in Chrome (giả lập) để debug.
- Đóng các việc Phase 1 giao lại: token dài trong URL trên điện thoại thật; HD ghép không có `Content-Length`; mở ZIP trên Android. (iOS: ghi vào tồn đọng.)
- Cập nhật system-design (§6 `/share`, trường `url`, lỗi HTML; §10 trang; §11 PWA; §13 CSP; §19), PLAN.md; viết `docs/phases/phase-2-summary.md`.
- *Khi làm (M16):*
  - *`scripts/phone-tunnel.sh` đã chạy thử: lấy được URL `trycloudflare.com`, `/healthz` + `/` qua tunnel trả 200, log cho thấy `client=` là IP công khai thật (không phải `127.0.0.1`). Sửa lỗi script bỏ sót server khi dừng (`trap` + `tail -f`).*
  - *Thêm dòng log mức `trace` "client identified" trong `limits::identify` (tắt mặc định; script bật riêng module này).*
  - *Thử luồng thật bằng Claude in Chrome (link mẫu TikTok video, TikTok slideshow qua link rút gọn, IG reel): kết quả đúng, thumbnail CDN thật hiện được, 0 vi phạm CSP. Không bấm tải trên Chrome của bạn (tránh tạo file); thay bằng `fetch` bản HD trong trang.*
  - *Checklist S24 và test WebKit: chờ bạn (xem tóm tắt §6).*
- ✅ Đạt E1–E9 (E1, E3 phần máy thật và E2 chờ: xem [tóm tắt](phase-2-summary.md)).

## 5. Chiến lược test

### 5.1 Rust (`cargo test`, không cần mạng)

| Phần | Kiểm |
|---|---|
| `extract_url` | bảng ≥ 25 ca (xem M11) |
| `/api/resolve` | tin nhắn có link → 200 + `url`; không link → 400; tin nhắn dài quá giới hạn → 400; vẫn bị rate limit như cũ |
| Trang | 200 + `Content-Type`; header CSP/Referrer-Policy; hash CSS trong CSP khớp; giá trị điền sẵn chứa HTML bị escape |
| Tài nguyên | hash đúng, `immutable`; `sw.js` / manifest `no-cache`; hash sai → 404 |
| Định tuyến lỗi | 404 HTML vs JSON; `/dl`, `/zip` lỗi → HTML khi điều hướng, JSON khi `fetch` |
| Nén | trang có `Content-Encoding` khi client hỗ trợ; `/dl`, `/zip` không bao giờ |

### 5.2 Giao diện tự động — Playwright (`tests/ui/`)

Chromium giả lập Android (Pixel/Galaxy) + **WebKit giả lập iPhone** (gần Safari nhất có thể chạy trên Linux — thay cho iPhone thật lúc này). `/api/resolve` và `/dl` được **giả lập trong trình duyệt** bằng fixture JSON → không phụ thuộc mạng, không bị TikTok chặn. Khoảng 12–15 kịch bản: phân tích thành công 6 loại, dán tin nhắn có link, từng mã lỗi, 429 đếm ngược, 410 tự làm mới link, lưu cả loạt có huỷ / vượt 150 MB, nhánh iOS (Web Share giả lập, bỏ HD), SW bỏ qua `/dl`. `package.json` riêng, chỉ dùng khi dev.

### 5.3 Thử tay & debug — Claude in Chrome

Mình dùng Claude in Chrome trên Chrome máy tính (giả lập kích thước điện thoại) để: thử luồng thật với 6 link mẫu, đọc console (lỗi JS, vi phạm CSP), xem request mạng (SW có chặn nhầm `/dl` không, header, mã lỗi), kiểm tra manifest / service worker. Mỗi milestone giao diện (M11–M15) có một lượt như vậy trước khi commit.

### 5.4 Lighthouse

`scripts/lighthouse.sh` — mobile (giả lập Moto G, 4G chậm), 3 lần/trang, lấy trung vị. Lighthouse 12+ đã bỏ nhóm "PWA" → PWA kiểm bằng DevTools (Application) + máy thật.

### 5.5 Máy thật — Samsung S24 Ultra (bạn chạy)

**Vì sao cần HTTPS**: service worker, cài PWA, Share Target, Clipboard, Web Share chỉ chạy trên HTTPS (trừ `localhost`). Điện thoại vào `http://192.168.x.x:8080` sẽ **không** test được. Cách dùng: **cloudflared quick tunnel** (đã có sẵn trên máy) — không cần tên miền, không cần cài chứng chỉ.

- URL tunnel là **công khai tạm thời** (ai có URL đều vào được) → chỉ bật khi test, tắt ngay sau; giới hạn mặc định vẫn bật.
- IP client: cloudflared kết nối vào từ `127.0.0.1` (nằm trong `TRUSTED_PROXIES`) và gửi `X-Forwarded-For` → server **dự kiến** thấy IP thật của điện thoại. Kiểm chứng ở đầu M16 bằng log; nếu mọi request đều thành `127.0.0.1` thì nâng tạm giới hạn như `e2e-live.sh`.
- Phân tích vẫn chạy từ IP nhà bạn (giống Phase 1), không phải IP datacenter.

Checklist (mỗi dòng ✅/❌ + ghi chú; ghi kèm phiên bản Chrome):

| Việc | S24 Ultra — Chrome |
|---|---|
| 6 link mẫu: phân tích + tải bản mặc định, file mở được | |
| Dán **nguyên tin nhắn** (copy từ Messenger/Zalo/TikTok) → lấy đúng link | |
| HD ghép (IG 1080p, FB 1440p): tải xong, xem được trong Thư viện | |
| Ảnh carousel / slideshow: tải từng ảnh | |
| "Lưu vào Ảnh" 1 video → vào Thư viện | |
| "Lưu cả loạt" IG 6 ảnh + TikTok 29 ảnh → vào Thư viện | |
| ZIP: tải xong, giải nén được (app Tệp của tôi) | |
| Mở trang > 60 phút rồi bấm tải → vẫn tải được (tự làm mới link) | |
| Cài PWA; mở từ màn hình chính | |
| Share Target: chia sẻ từ app IG / TikTok / FB → PWA tự phân tích | |
| Bật chế độ máy bay → trang offline | |
| Nút Dán | |
| *(tuỳ chọn)* Samsung Internet: phân tích + tải 1 file | |

iPhone Safari: **hoãn** — các dòng tương ứng (Lưu vào Ảnh, Thêm vào MH chính, mở ZIP trong app Tệp, HD ghép trên iPhone đời cũ) đưa vào mục tồn đọng của summary.

## 6. Ghi chú học (D16)

Mỗi milestone 1 bài trong **`docs/learn-rust/phase-2/`** (`m10-….md` … `m16-….md`). Phần Rust dự kiến gặp lần đầu: askama (template biên dịch, `#[derive(Template)]`, escape tự động), `include_bytes!`/`include_str!` và `const`/`static` cho tài nguyên, `LazyLock`, hash (sha2) + hex, trả response HTML/JSON theo header (`HeaderMap`, content negotiation), `Router::nest`/`merge` với lớp middleware riêng từng nhóm, `impl IntoResponse` cho trang, tách URL bằng iterator trên `&str`.

Mục **"Kiến thức web"** chỉ gồm các khái niệm quan trọng, **không** giải thích JS/HTML/CSS cơ bản: CSP (nonce/hash, vì sao cấm `style=""`), service worker (vòng đời install/activate/fetch, cập nhật phiên bản), Web Share + "lượt bấm" (user activation), PWA manifest + Share Target, cache bất biến bằng tên file có hash, `Sec-Fetch-*` / content negotiation, secure context (vì sao cần HTTPS khi test điện thoại).

## 7. Rủi ro trong Phase 2

| Rủi ro | Giảm thiểu |
|---|---|
| **Không có iPhone thật** → lỗi riêng của Safari iOS (Web Share nhiều file, cách Safari xử lý tải về, "lượt bấm") lọt qua | WebKit giả lập (Playwright) + làm đúng theo tài liệu WebKit/Apple; ghi rõ tồn đọng; kiểm khi có máy (sớm nhất Phase 4 khi đã deploy) |
| `extract_url` lấy nhầm link (tin nhắn có nhiều link, link dính chữ) | Chỉ lấy link thuộc whitelist; hiện "Đã lấy link: …" cho người dùng thấy; bảng test ≥ 25 ca từ tin nhắn thật |
| iOS mất "lượt bấm" → `navigator.share` bị từ chối | Luồng 2 bước (chuẩn bị → bấm "Lưu vào Ảnh") đã thiết kế sẵn (§5.3 system-design) |
| `<a href="/dl/…">` gặp lỗi → trang JSON thô | 2 lớp: JS làm mới link trước khi hết hạn + server trả HTML khi điều hướng (M12) |
| Share Target chỉ có sau khi **cài** PWA trên Android; không có trên iOS | Trang hướng dẫn nói rõ; iOS dùng nút Dán |
| TikTok chặn IP tạm khi phân tích nhiều lần lúc dev (Phase 1 §4.2) | Phát triển giao diện với API giả (fixture); chỉ dùng link thật khi thử tay / M16 |
| Thumbnail CDN đổi chính sách nhúng / CSP thiếu host | `img-src` dựng từ danh sách CDN; theo dõi console; `/thumb` là phương án dự phòng (§6) |
| CDN trả thumbnail chậm → kết quả hiện lâu | Kết quả hiện ngay với khung giữ chỗ, ảnh tải sau (`loading="lazy"`) |
| URL tunnel công khai bị người lạ dùng | Chỉ bật khi test; rate limit + giới hạn stream vẫn bật |

## 8. Việc ngoài code

- Cài plugin **frontend design** trước M10 (bạn làm) — dùng để thiết kế bố cục, bảng màu tím + xanh dương, thành phần giao diện.
- S24 Ultra sẵn sàng cho M16 (và các lần thử giữa chừng nếu cần).

## 9. Quyết định đã chốt (2026-11-25)

| # | Câu hỏi | Chốt |
|---|---|---|
| 1 | Cách hiển thị kết quả | Trang render bằng askama; JS gọi `/api/resolve` (JSON) rồi nhân bản `<template>`. Một đường đi duy nhất qua rate limit; không JS → `<noscript>` |
| 2 | Template + tài nguyên tĩnh | askama 0.16 + gói vào binary (`include_bytes!`, tên file có hash) |
| 3 | Chuỗi giao diện | Tiếng Việt viết thẳng trong template (+ khối JSON cho JS); `locales/` + tiếng Anh ở **Phase 5** |
| 4 | Test giao diện | Playwright (Chromium + WebKit) với API giả, trong `tests/ui/`; thử tay / debug bằng **Claude in Chrome** |
| 5 | Dán nguyên tin nhắn | **Có**: server tách link (`extract_url`) ở cả `/api/resolve` và `/share`; có hướng dẫn trên web; response trả `url` đã dùng |
| 6 | Màu & logo | Tông **tím + xanh dương**, pha màu sáng làm điểm nhấn khi cần; chế độ tối tự động; thiết kế cụ thể cùng plugin frontend design |
| 7 | Ghi chú học | `docs/learn-rust/phase-2/`; Rust như Phase 1 + chỉ các khái niệm web **quan trọng** (không giải thích JS cơ bản) |
| 8 | Thử máy thật | Samsung S24 Ultra (Android 17, Chrome) qua cloudflared quick tunnel; **iPhone: hoãn** thử tay, thay bằng WebKit giả lập |
| 9 | Xem trước | Chỉ thumbnail + thời lượng, không phát video |
| 10 | Đánh số milestone | M10–M16, tiếp nối Phase 1 |
