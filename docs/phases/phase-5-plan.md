# Phase 5 — Mở rộng cho dùng cá nhân · Kế hoạch

> Trạng thái: **Lộ trình chốt 2026-12-09**, đang làm M29 · Cách làm: (A) từng milestone + ghi chú ([docs/learn-rust/phase-5/](../learn-rust/phase-5/)), commit thẳng `master` (D16, D17). Mỗi bước bàn + chốt riêng trước khi làm.
> Bối cảnh: trang chỉ cho bạn (và có thể bạn bè, người thân) dùng, chạy trên Render free, khoá bằng link bí mật (D29, D30).

## 1. Lộ trình

| Thứ tự | Việc | Trạng thái |
|---|---|---|
| 1 | **M29 — Cập nhật yt-dlp / gallery-dl bằng Dependabot** | đang làm |
| 2 | YouTube **Shorts** (không làm video dài). Thử trên Render trước; nếu IP bị chặn thì làm chế độ cookies (tài khoản phụ), proxy là phương án cuối | chưa bàn chi tiết |
| 3 | X và Threads (bạn ít dùng; Threads làm theo tài liệu, có lỗi xử lý sau) | chưa bàn chi tiết |
| 4 | Tiếng Anh **và** tiếng Việt, có nút chuyển (bạn thích tiếng Anh; bạn bè, người thân có thể dùng) | chưa bàn chi tiết |

Link mẫu bạn gửi (2026-12-09):
- YouTube: `https://youtube.com/shorts/iUhKSn4tEgk?si=XYYTPLgN7Rf3PuHH`, `https://youtube.com/shorts/WPpEtqrUGjI?si=O6SYZm_5nxrjeJc0`
- X: `https://x.com/ishtwts/status/2130244242207645826?a=j2Sd45IHBFbFHx193Ws&s=19`, `https://x.com/TxmwP4MYZnZ1kPO/status/2130241725197341025?a=x3Rh6QkaHsuZc7Ccba4&s=09`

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
- [ ] **Task 4 — Commit, hỏi bạn rồi push**; kiểm trên GitHub tab *Insights → Dependency graph → Dependabot* rằng Dependabot đọc được `requirements.txt`.

### Điều cần để ý khi review
- Dependabot giữ nguyên extra `[default]` trong `yt-dlp[default]==…` khi nâng phiên bản.
- Workflow không chạy cho PR chỉ sửa tài liệu (lọc `paths`).
- Log phiên bản không lộ đường dẫn cấu hình ra ngoài (chỉ trong log server, như cảnh báo cũ).
