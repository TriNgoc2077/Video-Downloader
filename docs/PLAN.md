# Kế hoạch dự án — Web tải video Instagram / Facebook / TikTok / YouTube Shorts / X

> Trạng thái: **Phase 0 xong (local + VM AWS)**, VM Oracle chạy lại khi có tài khoản ([tóm tắt](phases/phase-0-summary.md)) · **Phase 1 xong** ([tóm tắt](phases/phase-1-summary.md)) · **Phase 2 xong** (M10–M16b, [tóm tắt](phases/phase-2-summary.md), đã thử trên S24; iPhone thật hoãn) · **Phase 3 xong ở local** (M17–M21, [tóm tắt](phases/phase-3-summary.md); trang pháp lý chờ người có chuyên môn đọc lại) · **Phase 4 hoàn thành một phần** ([tóm tắt](phases/phase-4-summary.md); phạm vi thu hẹp theo D36): **M22 xong** (IP AWS chạy được 5/6 loại bài, chỉ bài ảnh FB bị đòi đăng nhập), sửa link share Facebook + câu báo lỗi (2026-11-30); bàn pháp lý xong → **chỉ dùng cá nhân, deploy lên Render free** (2026-12-08, D29), khoá truy cập bằng link bí mật (D30) ([phase-4-plan.md](phases/phase-4-plan.md)); phần còn lại của Phase 4 **bỏ** (D36) · **Phase 5:** M29 Dependabot cập nhật yt-dlp **xong**, M30 YouTube Shorts **xong** (trên Render dùng **cookies tài khoản phụ**, D33, ~35 s mỗi link); M31 **X xong** (D34; bài bị đánh dấu nhạy cảm không tải được vì cần đăng nhập; Threads bỏ); M32 nút xoá ô nhập, M33 trang YouTube / X, M34–M35 **tiếng Anh + tiếng Việt** có nút `EN | VI` (D35) **xong, đã deploy** 2026-12-09 → **Phase 5 hoàn thành** ([tóm tắt](phases/phase-5-summary.md), [plan](phases/phase-5-plan.md)) · Trang pháp lý giữ và sửa cho đúng cách trang chạy bây giờ (D37, 2026-12-10)
> Cập nhật lần cuối: 2026-12-10
> Chi tiết kỹ thuật: [system-design.md](system-design.md)

## 1. Mục tiêu

> **Từ 2026-12-08 (D29):** không lên công khai. Trang chỉ cho bạn (và có thể bạn bè, người thân) dùng, khoá bằng link bí mật (D30). Các mục tiêu về SEO / Google và quy mô người dùng bên dưới **không còn áp dụng**, giữ lại để biết lịch sử.

- Web công khai, **không cần đăng nhập**, dán link là tải — dùng chủ yếu trên **điện thoại**.
- Nền tảng: **Instagram, Facebook, TikTok** (mở rộng sau).
- File **stream thẳng về thiết bị** người dùng, server không lưu file.
- Quy mô: **vài nghìn người/ngày**, thiết kế để scale lên **vài chục nghìn người/ngày**.
- Thước đo thành công: **lên trang 1 Google** với các từ khoá mục tiêu.
- Phụ: học Rust.

## 2. Quyết định đã chốt

| # | Quyết định | Ghi chú |
|---|---|---|
| D1 | Backend **Rust (axum)**, trích xuất bằng **yt-dlp chạy subprocess** | Sidecar Python thường trực để sau, nếu cần |
| D2 | Trang công khai **chỉ hỗ trợ nội dung công khai** | "Chế độ cá nhân" dùng cookies → Phase 5 (tuỳ chọn) |
| D3 | Host chính: **Oracle Cloud Always Free** (ARM) | Dự phòng: server tại nhà (IP dân dụng) |
| D4 | **Tiếng Việt trước**, tiếng Anh sau | Ngôn ngữ theo ngôn ngữ tìm kiếm qua `hreflang` |
| D5 | Không database ở MVP | Không tài khoản, không lịch sử |
| D6 | HTML render phía server (SSR), không SPA | SEO + tốc độ trên mobile |
| D7 | Có **PWA** + trang hướng dẫn cài PWA trên web | Android: Share Target; iOS: Add to Home Screen |
| D8 | Rebuild image **tự động** khi yt-dlp có bản mới, có canary + rollback | Xem system-design §15 |
| D9 | Email liên hệ / DMCA: **`contact@pastego.site`** (chốt 2026-11-25, thay Gmail ban đầu) | Hộp thư ở nhà cung cấp tên miền; **đã nhận thư thử** (2026-11-30) |
| D10 | Tài liệu dự án ở `docs/`; **mỗi phase xong có 1 bản tóm tắt** trong `docs/phases/` | Theo [template](phases/TEMPLATE.md) |
| D11 | Tên thương hiệu: **PasteGo**, tên miền **`pastego.site`** (chốt 2026-11-25) | Canonical dùng tên miền gốc, `www` chuyển về gốc (Phase 4) |
| D12 | Giấy phép mã nguồn: **MIT** | Xem [LICENSE](../LICENSE) |
| D13 | **HD bằng ffmpeg ghép hình + tiếng** có trong MVP | IG 1080p, FB 1440p; kèm nhãn tương thích (system-design §9) |
| D14 | **"Tải tất cả"** có trong MVP, 2 cách: **ZIP** và **lưu cả loạt** (Web Share → Ảnh/Thư viện, hoặc tải lần lượt) | system-design §5.3 |
| D15 | Bộ link mẫu Phase 0 là đủ; lỗi mới phát hiện khi dùng thật sẽ xử lý dần | Canary + log lỗi theo nền tảng (Phase 4) |
| D16 | Cách học Rust: **(A)** — làm từng milestone, mỗi milestone có ghi chú giải thích cho người mới trong `docs/learn-rust/phase-N/` (mỗi phase một thư mục; số milestone đánh tiếp nối: Phase 1 M1–M9, Phase 2 M10–M16) | Duyệt xong milestone mới sang milestone tiếp. Từ Phase 2: thêm khái niệm web **quan trọng**, không giải thích JS cơ bản |
| D17 | Commit thẳng vào `master`, mỗi milestone 1 commit | |
| D18 | Môi trường dev: yt-dlp + gallery-dl trong `.venv/` ở gốc repo (`scripts/dev-setup.sh`) | Docker ở Phase 4 |
| D19 | Giao diện: trang render bằng **askama**, CSS/JS **gói vào binary** (tên file có hash); kết quả do JS dựng từ `/api/resolve` (JSON) + `<template>` | Một đường đi qua rate limit; JS thuần, không build step, không thư viện ngoài |
| D20 | Chữ giao diện tiếng Việt viết thẳng trong template; `locales/` + tiếng Anh ở **Phase 5** | Thay bằng D35 (không có `locales/`) |
| D21 | **Dán nguyên tin nhắn**: server tự tách link IG/FB/TikTok đầu tiên trong văn bản (`/api/resolve` và `/share`), có hướng dẫn trên web | Response trả `url` đã dùng để người dùng thấy |
| D22 | Màu thương hiệu: **tím + xanh dương**, pha màu sáng làm điểm nhấn; chế độ tối tự động | Thiết kế chi tiết cùng plugin frontend design |
| D23 | Preview kết quả: **chỉ thumbnail + thời lượng**, không phát video | Không tốn lượt tải / băng thông |
| D24 | Test Phase 2: Playwright (Chromium + WebKit giả lập iPhone) với API giả; thử tay / debug bằng Claude in Chrome; máy thật: **Samsung S24 Ultra** (Android 17) qua cloudflared tunnel | **Chưa có iPhone** → thử tay iOS hoãn |
| D25 | **AWS EC2 t4g.small (Singapore) là host tạm** cho Phase 4A; D3 (Oracle) vẫn là đích lâu dài, chuyển trước khi credit AWS hết (01/2027) (chốt 2026-11-27) | Elastic IP `47.128.187.66`; sổ tay chuyển host ở M27 |
| D26 | Phase 4 chia **4A** (chạy thật, `noindex`) và **4B** (lên công khai khi có email, pháp lý, Telegram, host lâu dài) | [phase-4-plan.md](phases/phase-4-plan.md) §1 |
| D27 | Deploy: **VM tự kéo bản mới** từ GHCR, canary trên cổng phụ rồi mới đổi bản; cảnh báo tạm qua **GitHub issue** | Thay cho "CI SSH vào VM" ở system-design §15 (vẽ lại ở M26) |
| D28 | Phase 4 **không** dùng Cloudflare, **chưa** có analytics; CI chạy theo nhánh `master` | |
| D29 | **Không lên công khai**: chỉ deploy cho bạn dùng, trên **Render free** (Docker, Singapore), UptimeRobot ping `/healthz` để không ngủ. AWS đã dọn. Thay D25; 4B và phần lớn M24–M28 tạm dừng (chốt 2026-12-08) | Lý do: vấn đề pháp lý (xử lý IP, chuyển dữ liệu ra nước ngoài, điều khoản nền tảng) không đáng gánh cho một trang miễn phí. Sổ tay: [deploy-render.md](ops/deploy-render.md) |
| D30 | **Chế độ riêng tư**: đặt `ACCESS_KEY` thì chỉ trình duyệt đã mở `/unlock?key=…` một lần (cookie `pg_access`, 1 năm, giữ `sha256` của khoá chứ không giữ khoá) mới được trả lời; mọi request khác nhận `404` trơn, trừ `/healthz` và `/readyz`. Đổi khoá là thu hồi mọi thiết bị (chốt 2026-12-08) | Thay vì Basic Auth (phiền với PWA và share target) hay Cloudflare Access (phải dời DNS, thêm bên thứ ba). Code: `src/access.rs` |
| D31 | **Cập nhật yt-dlp / gallery-dl bằng Dependabot**: mở PR khi có bản mới (thứ Hai → thứ Sáu), workflow `tools-check` build image + chạy thử công cụ, bạn bấm merge là Render deploy. File ghim đổi tên `tools-versions.txt` → `requirements.txt` (chốt 2026-12-09) | Thay cho phần "tự rebuild khi yt-dlp có bản mới" của D8 / M26. Sổ tay: [deploy-render.md §5](ops/deploy-render.md) |
| D32 | **YouTube: chỉ video ≤ 3 phút** (Shorts), nhận mọi dạng link video (`/shorts/`, `watch?v=`, `youtu.be`, `/embed/`, `/live/`), chuẩn hoá về `watch?v=ID`. Dài hơn → lỗi `TOO_LONG`. Lựa chọn: **1080p + 720p H.264**, ghép bằng ffmpeg, tiếng gốc (không lấy bản YouTube tự lồng tiếng). Image có **Deno**; hình YouTube tải theo khúc 10 MB rồi đưa vào ffmpeg qua stdin (chốt 2026-12-09) | Không có Deno hoặc tải cả file một lần thì YouTube bóp ~450 KB/s và cắt kết nối. Chi tiết: [phase-5-plan.md §3](phases/phase-5-plan.md) |

| D33 | **YouTube dùng cookies của tài khoản phụ** khi IP Render bị chặn ("Sign in to confirm you're not a bot", thấy 2026-12-09). `YOUTUBE_COOKIES_FILE` trỏ tới file Netscape (trên Render: Secret File); chỉ gửi cho YouTube, mỗi lượt chạy dùng một bản chép `600` trong `/tmp` rồi xoá. Câu "not a bot" giờ là `UPSTREAM_BLOCKED` thay vì `INTERNAL`. Máy free mất ~35 s mỗi link YouTube (CPU: Deno giải thử thách; client `visionos` nhanh hơn nhưng không nhận cookies) → timeout 90/100 s, trang chờ 105 s, yt-dlp có cache riêng cho YouTube. Proxy vẫn là phương án cuối (chốt 2026-12-09) | Sổ tay: [deploy-render.md §6](ops/deploy-render.md). Cookies hết hạn sau vài tuần → xuất lại |
| D34 | **X (Twitter)**: nhận `x.com` / `twitter.com` (cả `www.`, `mobile.`), không nhận `t.co`; link bài → `https://x.com/i/status/<id>`, bỏ hết query. yt-dlp trước (nhiều cỡ MP4, bỏ HLS), bài chỉ có ảnh → gallery-dl (ảnh gốc); bài vừa ảnh vừa video chỉ lấy video. Không có giới hạn riêng. Link X chạy yt-dlp chỉ với extractor `twitter` (tweet có link sang trang khác không được đi theo link đó). **Threads không làm**: yt-dlp / gallery-dl không hỗ trợ, bạn không dùng (chốt 2026-12-09) | Mạng máy nhà chặn X → câu lỗi + fixture lấy từ mã nguồn công cụ, thử thật trên Render. IP bị chặn thì cookies tài khoản phụ như D33. [phase-5-plan.md §4](phases/phase-5-plan.md) |
| D35 | **Tiếng Anh + tiếng Việt, cùng địa chỉ**: cookie `pg_lang` (1 năm, `HttpOnly`, `SameSite=Lax`, `Secure` khi base URL là https) → thẻ đầu của `Accept-Language` (`vi…` → Việt, còn lại → Anh) → không có thì tiếng Việt. Nút `EN \| VI` là link `/lang/{vi\|en}?next=` (303; `next` chỉ nhận đường dẫn trong `site::PAGES`, còn lại về `/`); điện thoại chỉ hiện nút của ngôn ngữ còn lại. Chữ ngắn trong `src/text.rs` (struct, thiếu bản dịch = lỗi biên dịch); nội dung dài là template riêng `templates/en/…` (enum askama mỗi biến thể một template). Bộ nhớ đệm render hai bản; `Vary: Cookie, Accept-Language`, `Content-Language`; lỗi JSON dịch bằng middleware. Trang pháp lý giữ tiếng Việt (có dòng báo ở bản Anh), trang offline ghi cả hai, manifest không đổi. Kèm: nút xoá ô nhập (M32), trang `/tai-video-youtube`, `/tai-video-x` (M33) (chốt 2026-12-09) | Thay vì địa chỉ `/en/…` (chỉ lợi cho SEO, trang đã khoá) hay JavaScript thay chữ (chớp chữ). [phase-5-plan.md §5](phases/phase-5-plan.md) |
| D36 | **Phase 4 dừng ở mức "hoàn thành một phần"**: giữ M22, Docker image (phần cốt lõi của M23), Render + UptimeRobot (D29), khoá truy cập (D30), Dependabot (D31, thay phần tự cập nhật yt-dlp của M26). **Bỏ hẳn**: CI + GHCR (M24), Caddy / VM (M25), canary + rollback tự động (M26), chạy 7 ngày + chỉ số (M27), lên công khai 4B (M28), Telegram, Oracle (D3), người có chuyên môn đọc lại pháp lý. Thay D3, D25–D28 (chốt 2026-12-10) | Trang chỉ một người dùng: rollback bằng nút **Rollback** của Render, biết hỏng khi dùng. [phase-4-summary.md](phases/phase-4-summary.md) |
| D37 | **Trang pháp lý giữ, sửa cho đúng** cách trang chạy bây giờ (Render, Cloudflare của Render, cookie ngôn ngữ + mở khoá, YouTube / X, cookies tài khoản phụ), thêm một dòng "trang dùng cá nhân, có khoá truy cập". Không gỡ route / template (chốt 2026-12-10) | Thay vì gỡ hẳn (đổi ~10 file Rust + test) hay gộp thành một trang |

### Chưa chốt

- ~~**Tài khoản Oracle**~~: không còn cần, host là Render (D29, D36).

## 3. Lộ trình

Mỗi phase có **điều kiện hoàn thành** rõ ràng và kết thúc bằng tài liệu `docs/phases/phase-N-summary.md`.

### Phase 0 — Kiểm tra tính khả thi · ✅ local xong (phần VM dời sang Phase 4)
Chạy yt-dlp (+ gallery-dl cho bài ảnh) với link mẫu trên **máy local**, sau đó trên **VM Oracle**:
- IG: reel, carousel, story công khai · FB: video, reel · TikTok: video, slideshow ảnh

Ghi lại cho mỗi link: có mp4 progressive (sẵn hình + tiếng) không; link CDN cần header/cookie gì; tải trực tiếp có 403 không; thumbnail có bị chặn cross-origin (CORP) không; IP datacenter có bị chặn/đòi đăng nhập không.

✅ Xong khi: có bảng kết quả 3 nền tảng × 2 môi trường + kết luận **đi tiếp / cần proxy dân dụng / chuyển server nhà**.

### Phase 1 — Backend lõi (Rust)
Nhận diện + chuẩn hoá URL (mở link rút gọn), `Extractor` trait + yt-dlp + gallery-dl + router, `/api/resolve`, `/dl/{token}` (progressive + HD ghép bằng ffmpeg), `/zip/{token}`, token mã hoá, rate limit, whitelist, giới hạn dung lượng. Unit test + integration test với extractor giả lập.

✅ Xong khi: `curl` tải được video (thường + HD), ảnh và ZIP cả 3 nền tảng; server không ghi file xuống đĩa; RAM ổn định với 20 lượt tải đồng thời.

**Đã đạt 2026-11-24** — [phase-1-summary.md](phases/phase-1-summary.md).

### Phase 2 — Giao diện mobile-first + PWA
Trang chủ, trang kết quả (preview, chọn chất lượng, carousel, **"Tải tất cả": ZIP / lưu cả loạt**, nút **"Lưu vào Ảnh"** qua Web Share), trạng thái lỗi rõ ràng, tiếng Việt. PWA: manifest, service worker (chỉ cache tài nguyên tĩnh), Share Target, **trang hướng dẫn cài PWA** (Android / iOS).

✅ Xong khi: tải trọn vẹn trên Android Chrome + iPhone Safari; cài được PWA trên cả hai; Lighthouse mobile ≥ 95.

*Điều chỉnh khi chốt plan (2026-11-25, D24)*: chưa có iPhone → iPhone kiểm bằng WebKit giả lập, thử tay hoãn. Thêm "dán nguyên tin nhắn" (D21). Chi tiết: [phase-2-plan.md](phases/phase-2-plan.md) (M10–M16).

**Phần tự động xong 2026-11-25** — Lighthouse 100 cả 4 nhóm, trang chủ 27,4 KB, 177 test Rust + 60 test giao diện; chờ checklist S24 + test WebKit ([phase-2-summary.md](phases/phase-2-summary.md)).

### Phase 3 — Trang pháp lý + nền tảng SEO
Điều khoản, Quyền riêng tư, Bản quyền/DMCA, tuyên bố không liên kết với Meta/TikTok. Landing page theo từ khoá dài, FAQ/hướng dẫn, meta/OG, sitemap, robots. Tên miền: `pastego.site`. Kế hoạch chi tiết: [phase-3-plan.md](phases/phase-3-plan.md).

✅ Xong khi: mọi trang **sẵn sàng index** (meta, canonical, OG, sitemap, robots đúng; Lighthouse ≥ 95 mọi trang) và nội dung pháp lý khớp với cách hệ thống chạy. *Index + Search Console + Core Web Vitals thật chuyển sang cuối Phase 4 (cần trang chạy trên tên miền).*

### Phase 4 — Deploy + vận hành
**Chạy lại Phase 0 trên VM** (chặn IP datacenter? URL CDN có gắn IP?) → điều chỉnh nếu cần. Docker (arm64) trên Oracle VM + Caddy + tên miền, CI/CD GitHub Actions, tự rebuild khi yt-dlp có bản mới, canary mỗi giờ, analytics không cookie. Từ Phase 3: CDN (Cloudflare) cache HTML, xoay vòng log giữ tối đa 7 ngày. Kế hoạch chi tiết: [phase-4-plan.md](phases/phase-4-plan.md).

*D36 (2026-12-10): dừng ở mức hoàn thành một phần, điều kiện bên dưới phần lớn bỏ; xem [phase-4-summary.md](phases/phase-4-summary.md).*

✅ Xong khi: chạy ổn định 1 tuần; canary phát hiện được lỗi khi cố tình làm hỏng; rollback tự động hoạt động. Thêm (chuyển từ Phase 3): trang được Google index, Search Console không lỗi, Core Web Vitals xanh (hoặc "chưa đủ dữ liệu" khi lượt truy cập còn ít).

### Phase 5 — Mở rộng (sau MVP)
**Lộ trình chốt 2026-12-09** ([phase-5-plan.md](phases/phase-5-plan.md)): M29 Dependabot cập nhật yt-dlp → YouTube Shorts (cookies nếu IP bị chặn) → X (Threads bỏ, D34) → tiếng Anh + tiếng Việt có nút chuyển. Danh sách ban đầu:
Tiếng Anh (`/en/`, hreflang) · YouTube Shorts / X / Threads · sidecar Python · proxy dân dụng nếu bị chặn · chế độ cá nhân với cookies · kế hoạch scale chục nghìn người/ngày (system-design §17).
