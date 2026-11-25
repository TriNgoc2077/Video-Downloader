# M21 — Kiểm tra tổng

> Code của bài này: [`scripts/lighthouse.sh`](../../../scripts/lighthouse.sh) (`DARK=1`), [`docs/phases/phase-3-summary.md`](../../phases/phase-3-summary.md)

M21 không có Rust mới. Bài này ghi lại **cách kiểm** một phase trước khi gọi là xong, và vài thủ thuật bash dùng trong lúc kiểm.

---

## 1. Ba lớp kiểm, mỗi lớp bắt một loại lỗi

| Lớp | Bắt được | Không bắt được |
|---|---|---|
| `cargo test` (225 test, không mạng) | Sai logic, sai HTML so với danh sách trang, lời hứa trên trang lệch hằng số trong code, log rò dữ liệu | Giao diện trông thế nào, trình duyệt thật chạy JS ra sao |
| Playwright (125 test, API giả) | JS, CSP, link nội bộ, giao diện sáng / tối trên Chromium + WebKit | Dữ liệu thật của TikTok / Meta, máy chủ thật |
| Thử thật (yt-dlp thật, Claude in Chrome) | Đường đi trọn vẹn: link thật → kết quả → thumbnail thật; danh sách gỡ khi server đang chạy | Chỉ thử vài trường hợp, không lặp lại tự động |

Mỗi lớp bổ sung cho lớp kia: test giả thì nhanh và lặp lại được, thử thật thì bắt được chỗ test giả đã giả định sai.

## 2. Đo Lighthouse ở chế độ tối

```bash
--chrome-flags="--headless=new --no-first-run${DARK:+ --force-dark-mode}"
```

`${DARK:+ chữ}` là cú pháp bash: **nếu** biến `DARK` có giá trị (không rỗng) thì thay bằng `chữ`, không thì thay bằng rỗng. `DARK=1 scripts/lighthouse.sh` thêm `--force-dark-mode` (Chrome báo `prefers-color-scheme: dark` cho trang). Phần Accessibility đo lại độ tương phản của chế độ tối.

## 3. Chờ một điều kiện mà không `sleep` mù

Để kiểm "trong vòng 1 phút bài bị chặn", vòng lặp gọi `/api/resolve` mỗi 6 giây và dừng ngay khi thấy `451`:

```bash
for i in $(seq 1 14); do
  code=$(curl -s -o /dev/null -w '%{http_code}' … /api/resolve)
  echo "$(date +%T) $code"
  [ "$code" = 451 ] && break
  …
done
```

`curl -o /dev/null -w '%{http_code}'` bỏ thân phản hồi, chỉ in mã HTTP. Kết quả thật: file sửa lúc 08:20:12, server nạp lại lúc 08:21:01 (49 giây), request kế tiếp nhận `451`.

## 4. Đọc log như người kiểm tra quyền riêng tư

Sau khi thử thật, `grep` log tìm chính link, id bài và IP vừa dùng:

```bash
sed 's/\x1b\[[0-9;]*m//g' server.log | grep -c "7658861391901740308\|dung.mat_ket_noi\|127.0.0.1"
```

`sed 's/\x1b\[[0-9;]*m//g'` bỏ mã màu ANSI của log dạng `pretty` trước khi tìm. Kết quả: chỉ còn dòng `PasteGo listening addr=127.0.0.1:8099` (địa chỉ của server, không phải của người dùng).

---

## Kiến thức web: "sẵn sàng index" khác "đã được index"

Phase 3 dừng ở **sẵn sàng**: thẻ đúng, sitemap đúng, trang nhanh. Còn **được index** thì phụ thuộc thứ chỉ có khi trang chạy trên tên miền thật: Google tìm thấy sitemap, thu thập, đánh giá. Core Web Vitals "thật" lấy từ trình duyệt của người dùng thật (dữ liệu CrUX), không phải từ Lighthouse trên máy mình. Vì vậy ba điều kiện đó nằm ở cuối Phase 4, và checklist "trước khi lên mạng" nằm trong [phase-3-summary.md](../../phases/phase-3-summary.md) §6.

## Thử tay

1. `DARK=1 RUNS=1 scripts/lighthouse.sh /lien-he`: một lần đo, chế độ tối.
2. Chạy server với `TAKEDOWN_FILE=/tmp/td.txt` (file rỗng), dán một link, rồi `scripts/takedown-key.sh <link>` và thêm dòng in ra vào file. Đợi tối đa một phút rồi dán lại.
