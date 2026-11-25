# Phase 2 — Giao diện mobile-first + PWA · Tóm tắt

> Trạng thái: **xong (M10–M16 + M16b, 2026-11-25)**. Bạn đã thử trên S24 Ultra và báo ổn; test WebKit đã chạy. Còn lại: thử tay trên iPhone thật (hoãn, chưa có máy). · Plan: [phase-2-plan.md](phase-2-plan.md) (các quyết định lúc làm ghi ở mục *"Khi làm"* của từng milestone) · Ghi chú học: [learn-rust/phase-2/](../learn-rust/README.md)

## 1. Mục tiêu

Người dùng mở trang trên điện thoại, dán link (hoặc **cả tin nhắn có link**), hoặc chia sẻ từ app, rồi xem preview, chọn chất lượng và lưu file về máy: vào Tải xuống hoặc thẳng vào app Ảnh. Trang cài được thành PWA.

## 2. Kết quả theo điều kiện hoàn thành

| # | Điều kiện | Kết quả |
|---|---|---|
| E1 | Android (S24 Ultra) tải trọn vẹn 6 link mẫu, Lưu vào Ảnh | ✅ Bạn thử qua `scripts/phone-tunnel.sh` và báo ổn (2026-11-25). Phát hiện duy nhất: thiếu nút đổi sáng/tối (đã thêm ở M16b). Trước đó đã kiểm những gì làm được trên máy tính: luồng thật qua Chrome máy tính (TikTok video, TikTok slideshow 29 ảnh + nhạc qua link rút gọn, IG reel); `fetch` bản HD IG 2 MB, giữ tên file UTF-8; tunnel lấy được URL HTTPS, IP thật đi qua `X-Forwarded-For` |
| E2 | iPhone (giả lập WebKit) | ✅ Project `iphone` (iPhone 15): **33/34** (ca bỏ qua là ca hướng dẫn Android). Cần chặn service worker trong project này để API giả hoạt động (xem M16b); 2 test service worker vẫn chạy trên WebKit. Thử tay trên iPhone thật: hoãn |
| E3 | PWA cài được, Share Target, offline | ✅ Bạn báo ổn trên S24. Phần tự động: manifest + icon + service worker (test Rust), offline + bỏ qua `/api` + luồng `/share` (Playwright, Chromium). service worker + offline chạy được cả trên WebKit. Lighthouse không còn chấm "installable" (bỏ từ v12) |
| E4 | Lighthouse mobile ≥ 95 cả 4 nhóm | ✅ `/` **100 / 100 / 100 / 100** (đo lại sau M16b: vẫn 100, CLS 0), `/huong-dan-cai-dat` **100 / 100 / 100 / 100** (trung vị 3 lần, Lighthouse 13.6.0). Accessibility chế độ tối: 100 (`/`, `/huong-dan-cai-dat`, `/offline`) |
| E5 | Mọi mã lỗi có trạng thái giao diện đúng | ✅ Playwright: `NO_LINK_FOUND`/`INVALID_URL`, riêng tư, `429` đếm ngược theo `Retry-After`, `503` + Thử lại, mất mạng + Thử lại, link hết hạn (tự làm mới, cả giữa lúc lưu cả loạt), `429 TOO_MANY_DOWNLOADS` giữa loạt, quá 150 MB. Rust: trang lỗi HTML cho `/dl`, `/zip` khi mở bằng trình duyệt |
| E6 | An toàn | ✅ 0 vi phạm CSP (Playwright `cspGuard` + Claude in Chrome với thumbnail thật từ CDN TikTok/IG); tiêu đề chứa `<img onerror>`/`<script>` hiện như chữ; `script_json` chặn `</script>`; `/share` không lọt HTML; service worker không đụng `/api`, `/dl`, `/zip`, `/share` (test nguồn + test offline) |
| E7 | Trang chủ ≤ 60 KB, không web font, không thư viện JS | ✅ **28,9 KB** sau M16b (27,4 KB trước đó) (Lighthouse `total-byte-weight`); HTML trang chủ 8,9 KB khi nén br (28 KB gốc, gồm CSS inline + các `<template>`), `app.js` 6,3 KB nén; `save.js` chỉ tải khi bấm lưu |
| E8 | fmt, clippy, test, `node --check`, test giao diện | ✅ `cargo fmt --check`, `clippy -D warnings`, **177** test Rust (8 test mạng thật bị `#[ignore]` như Phase 1), `node --check` mọi file JS, Playwright **101 qua, 1 bỏ qua** (`android` + `iphone` + `desktop`) |
| E9 | Tài liệu tóm tắt | ✅ File này |

## 3. Đã làm

| Milestone | Commit | Nội dung |
|---|---|---|
| M10 | `d43d2a1`, `d84ce74` | askama (`base`, `home`, `error`), file tĩnh trong binary với tên có hash + `immutable`, CSS inline + CSP hash, `img-src` từ danh sách CDN, nén chỉ cho trang, 404 HTML. Thiết kế: ô dán đổ gradient, bút dạ quang, chế độ tối; sửa bố cục desktop 2 cột |
| M11 | `296f406` | `extract_url` (34 ca test), `NO_LINK_FOUND`, trường `url`, `app.js` (dán, Enter, nút Dán, `AbortController`, khung chờ, lỗi theo mã, đếm ngược 429), bộ test Playwright với API giả |
| M12 | `4816cd8` | Thẻ kết quả (thumbnail, thời lượng, chất lượng khác, ghi chú tương thích), lưới nhiều ảnh + nhạc nền, làm mới link trước khi hết hạn, trang lỗi HTML cho `/dl`/`/zip` |
| M13 | `e3f08ac` | `save.js`: Lưu vào Ảnh (2 lần bấm, tiến độ), Tải tất cả (`<dialog>`: Ảnh / lần lượt / ZIP), `410`/`429` giữa chừng |
| M14 | `30a2e20` | Manifest, icon, service worker, `/offline`, `/share` |
| M15 | `215a4e8` | `/huong-dan-cai-dat`, `scripts/lighthouse.sh`, vùng chạm 48 px, bỏ CLS của nút Dán |
| M16 | `218d2f5` | `scripts/phone-tunnel.sh`, dòng log `client identified` (mức `trace`), cập nhật system-design v0.4, tóm tắt |
| M16b | (commit này) | Nút sáng / tối trên header (`theme.js` inline, CSP hash), test WebKit chạy được (`serviceWorkers: 'block'` cho `iphone`) |

## 4. Phát hiện / bài học

- **CSP hash cần đo trên HTML thật.** Test lấy đúng nội dung `<style>` trong response để băm. Test kiểu này bắt được cả việc template làm thay đổi CSS, và bắt được luôn một comment CSS có chữ `style=""`.
- **Specificity**: `.oops p` (2 lớp) đè `.display` (1 lớp) nên số 404 mất gradient. Sửa bằng class riêng (`.oops-msg`).
- **ImageMagick không vẽ đúng SVG** (mất gradient + nét, ra icon đen) → vẽ bằng Chrome headless.
- **`trap` trong bash không chạy khi đang kẹt ở `tail -f`** → server bị bỏ lại sau khi dừng script tunnel. Sửa bằng chạy nền + `wait`; đã thử lại.
- **IP qua tunnel đúng như thiết kế M8**: `peer=127.0.0.1`, `client=` là IP công khai thật.
- **CLS từ trạng thái ban đầu**: nút ẩn rồi mới hiện thì gây xê dịch. HTML nên mang trạng thái phổ biến nhất.
- Dữ liệu thật: bản 1080p "limited" (HEVC) của TikTok **nhỏ hơn** bản 540p h264 (1,5 MB so với 2,5 MB). Nút chính vẫn là bản h264 vì xem được ở mọi nơi.
- **WebKit + service worker**: khi worker đã điều khiển trang, `page.route` của Playwright không thấy request nữa (kể cả request worker để đi thẳng). Trước đó còn tưởng WebKit không có service worker; thực ra có, và 2 test PWA giờ chạy được trên WebKit.
- **Chỉ theo `prefers-color-scheme` là chưa đủ**: người để máy tối vẫn có lúc muốn trang sáng. Lỗi này chỉ lộ ra khi thử trên máy thật.
- Instagram không trả thời lượng (`duration: null`): thẻ IG không có nhãn thời lượng.

## 5. Quyết định mới hoặc thay đổi

Lúc làm, advisor bị quá tải, nên các quyết định được tự chốt **theo plan**. Chi tiết ở mục *"Khi làm"* của từng milestone trong plan; ADR mới là ADR-15 đến ADR-17 trong system-design. Tóm tắt:

- Nút chính **"Lấy video"** (bạn đổi), gradient tím sang xanh dương, hiệu ứng chỉ dùng `transform`/`opacity`/gradient tĩnh; tương phản chữ trên gradient tự tính (≥ 4,8:1).
- Mã lỗi riêng `NO_LINK_FOUND`; body `/api/resolve` 4 KB → 16 KB; ô nhập ≤ 4000 ký tự; server tìm trong 12 KB đầu.
- `url` trong response = link trong tin nhắn (chưa mở link rút gọn).
- Dán là tự phân tích; Enter để gửi; ô nhập không có `name`.
- Link tải không có thuộc tính `download`; lỗi khi trình duyệt mở link → trang HTML (ADR-15).
- Lưu vào Ảnh: 2 lần bấm trên mọi máy, chọn bản `universal`, ngân sách 150 MB cho cả loạt, nhạc không vào Ảnh (ADR-16).
- "Tải tất cả" là một `<dialog>`; ZIP thành một lựa chọn trong đó.
- Service worker chỉ cache `/static` + `/offline` (ADR-17); `/offline` là route, không phải file tĩnh.
- `/share` đọc query dễ dãi (`RawQuery`), `noindex`, JS xoá query khỏi thanh địa chỉ.
- `robots.txt` chưa cần (404 vẫn SEO 100) → Phase 3.
- `app.css` ~15 KB (nén ~4 KB), vượt mục tiêu 12 KB tự đặt ở M10: chấp nhận, không minify.
- Playwright 1.65.0 + Lighthouse 13.6.0 ghim trong `tests/ui/package.json`.
- **M16b (sau khi thử S24)**: một nút bật/tắt "Giao diện tối" (`aria-pressed`), không có lựa chọn "Tự động" riêng: chọn trùng giao diện điện thoại thì xoá lựa chọn đã lưu. Script inline trong `<head>`, CSP cho phép bằng hash, để không nháy giao diện. Không dùng `light-dark()` (iOS < 17.5 không hỗ trợ). Lưu ở `localStorage` (`pg-theme`), không dùng cookie: server không cần biết. Project `iphone` chặn service worker.

## 6. Việc còn tồn đọng

| Việc | Ai / khi nào |
|---|---|
| Thử lại nút sáng / tối trên S24 (M16b, mục "Thử tay") | Bạn, khi tiện |
| iPhone thật: Lưu vào Ảnh, Thêm vào MH chính, ZIP trong app Tệp, HD ghép trên máy cũ, hướng dẫn cài viết theo tài liệu Apple | Khi có máy (sớm nhất Phase 4, đã có tên miền) |
| Việc Phase 1 giao lại: token dài trong URL trên máy thật; HD ghép không có `Content-Length` (thanh tiến độ chạy không xác định); mở ZIP trên Android | Cùng checklist S24 |
| Trang hướng dẫn: CLS 0,034 khi nút "Cài PasteGo" hiện ra (`beforeinstallprompt`) | Nhỏ (< 0,1 là "tốt"); để nguyên |
| `robots.txt`, sitemap, meta theo từ khoá, landing page | Phase 3 |
| Samsung Internet (tuỳ chọn trong checklist) | Bạn, nếu tiện |

## 7. Đầu vào cho Phase 3 (pháp lý + SEO)

- Thêm trang = struct template + handler + một dòng route (xem bài M15); `base.html` đã có `title`, `description`, `meta`, `scripts` là các block.
- Câu chữ tiếng Việt nằm trong template + khối `#pg-text`; Phase 5 tách ra `locales/`.
- `/share`, `/offline`, trang lỗi đã `noindex`; `robots.txt` cần chặn `/api/`, `/dl/`, `/zip/`, `/share`.
- `scripts/lighthouse.sh <đường-dẫn…>` đo được mọi trang mới.
