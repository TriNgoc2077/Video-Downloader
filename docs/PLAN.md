# Kế hoạch dự án — Web tải video Instagram / Facebook / TikTok

> Trạng thái: **Phase 0 — xong phần local, chờ VM Oracle** ([tóm tắt](phases/phase-0-summary.md))
> Cập nhật lần cuối: 2026-11-23
> Chi tiết kỹ thuật: [system-design.md](system-design.md)

## 1. Mục tiêu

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
| D9 | Email liên hệ / DMCA: `tringoc.4w@gmail.com` | Sau có thể đổi sang `contact@<tên-miền>` forward về Gmail |
| D10 | Tài liệu dự án ở `docs/`; **mỗi phase xong có 1 bản tóm tắt** trong `docs/phases/` | Theo [template](phases/TEMPLATE.md) |
| D11 | Tên thương hiệu: **PasteGo** (cũng là tên miền) | Đuôi tên miền chọn sau, trước Phase 3 |
| D12 | Giấy phép mã nguồn: **MIT** | Xem [LICENSE](../LICENSE) |

### Chưa chốt

- **Đuôi tên miền** của PasteGo (`.com`, `.vn`, `.app`…) — cần trước Phase 3 (SEO).
- **Tài khoản Oracle** — phần Phase 0 trên VM làm sau khi có tài khoản.
- **HD bằng ffmpeg ghép** (IG 1080p, FB 1440p) — đưa vào MVP hay để Phase 5? (Phase 0: rẻ, 0,4s; nhưng VP9/AV1 có thể không xem được trên iPhone cũ.)
- **"Tải tất cả" dạng ZIP** cho bài nhiều ảnh — đưa vào MVP? (TikTok mẫu có 29 ảnh.)

## 3. Lộ trình

Mỗi phase có **điều kiện hoàn thành** rõ ràng và kết thúc bằng tài liệu `docs/phases/phase-N-summary.md`.

### Phase 0 — Kiểm tra tính khả thi · ⏳ local xong, VM chờ
Chạy yt-dlp (+ gallery-dl cho bài ảnh) với link mẫu trên **máy local**, sau đó trên **VM Oracle**:
- IG: reel, carousel, story công khai · FB: video, reel · TikTok: video, slideshow ảnh

Ghi lại cho mỗi link: có mp4 progressive (sẵn hình + tiếng) không; link CDN cần header/cookie gì; tải trực tiếp có 403 không; thumbnail có bị chặn cross-origin (CORP) không; IP datacenter có bị chặn/đòi đăng nhập không.

✅ Xong khi: có bảng kết quả 3 nền tảng × 2 môi trường + kết luận **đi tiếp / cần proxy dân dụng / chuyển server nhà**.

### Phase 1 — Backend lõi (Rust)
Nhận diện + chuẩn hoá URL, `Extractor` trait + yt-dlp, `/api/resolve`, `/dl/{token}`, `/thumb/{token}`, token mã hoá, rate limit, whitelist, giới hạn dung lượng. Unit test + integration test với extractor giả lập.

✅ Xong khi: `curl` tải được video cả 3 nền tảng; server không ghi file xuống đĩa; RAM ổn định với 20 lượt tải đồng thời.

### Phase 2 — Giao diện mobile-first + PWA
Trang chủ, trang kết quả (preview, chọn chất lượng, carousel), trạng thái lỗi rõ ràng, tiếng Việt. PWA: manifest, service worker (chỉ cache tài nguyên tĩnh), Share Target, **trang hướng dẫn cài PWA** (Android / iOS).

✅ Xong khi: tải trọn vẹn trên Android Chrome + iPhone Safari; cài được PWA trên cả hai; Lighthouse mobile ≥ 95.

### Phase 3 — Trang pháp lý + nền tảng SEO
Điều khoản, Quyền riêng tư, Bản quyền/DMCA, tuyên bố không liên kết với Meta/TikTok. Landing page theo từ khoá dài, FAQ/hướng dẫn, meta/OG, sitemap, robots, Search Console. Chốt tên miền.

✅ Xong khi: trang được index, Search Console không lỗi, Core Web Vitals xanh.

### Phase 4 — Deploy + vận hành
Docker (arm64) trên Oracle VM + Caddy + tên miền, CI/CD GitHub Actions, tự rebuild khi yt-dlp có bản mới, canary mỗi giờ, analytics không cookie.

✅ Xong khi: chạy ổn định 1 tuần; canary phát hiện được lỗi khi cố tình làm hỏng; rollback tự động hoạt động.

### Phase 5 — Mở rộng (sau MVP)
Tiếng Anh (`/en/`, hreflang) · ffmpeg mux HD cho FB · YouTube Shorts / X / Threads · sidecar Python · proxy dân dụng nếu bị chặn · chế độ cá nhân với cookies · kế hoạch scale chục nghìn người/ngày (system-design §17).
