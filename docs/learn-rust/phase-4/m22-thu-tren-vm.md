# M22 — Chạy lại Phase 0 trên VM: IP datacenter có bị chặn không?

> Không có code Rust. Script dùng lại: [`spikes/phase0/`](../../../spikes/phase0/) · Kết quả: [phase-0-summary.md](../../phases/phase-0-summary.md) §3.6 · Plan: [phase-4-plan.md](../../phases/phase-4-plan.md) M22

Từ Phase 4, ghi chú học nói về **vận hành (DevOps)**: làm gì trên máy chủ, vì sao, và cách tự làm lại. M22 là bài ngắn vì chỉ có một thí nghiệm. Bài này giải thích:

1. Vì sao thử trên VM **trước** khi viết Dockerfile.
2. Các bước đã làm trên VM, đủ để bạn tự gõ lại.
3. Hai câu hỏi đã có đáp án: IP có bị chặn không, URL CDN có gắn IP không.
4. Kiến thức vận hành: IP datacenter và "uy tín IP", swap, wheel arm64, SSH và Security Group.

---

## 1. Làm thí nghiệm rẻ nhất trước

Toàn bộ Phase 4 (Docker, Caddy, CI, canary) đều vô ích nếu Instagram / Facebook / TikTok chặn IP của máy chủ. Nên câu hỏi đó phải trả lời **trước**, bằng cách rẻ nhất: chạy đúng các script của Phase 0 trên VM, không cần build gì.

Nguyên tắc chung khi vận hành: **kiểm giả định nguy hiểm nhất trước, bằng thí nghiệm nhỏ nhất**. Ở đây thí nghiệm là 5 lệnh và vài phút.

## 2. Các bước trên VM

Đăng nhập: `ssh pastego` (khai báo trong `~/.ssh/config`: IP, user `ubuntu`, file khoá `.pem`).

**a. Thêm swap 2 GB.** Máy có 1,8 GiB RAM. Một lượt yt-dlp tốn ~70 MB, ffmpeg ghép HD tốn thêm. Nếu hết RAM, Linux giết tiến trình (OOM killer). Swap là "RAM dự phòng" trên đĩa: chậm, nhưng chống chết đột ngột.

```bash
sudo fallocate -l 2G /swapfile        # tạo file 2 GB
sudo chmod 600 /swapfile              # chỉ root đọc được (swap có thể chứa dữ liệu trong RAM)
sudo mkswap /swapfile && sudo swapon /swapfile
echo '/swapfile none swap sw 0 0' | sudo tee -a /etc/fstab   # bật lại sau mỗi lần khởi động
free -h                               # kiểm: dòng Swap: 2.0Gi
```

**b. Cài công cụ đúng phiên bản đã ghim.**

```bash
sudo apt-get install -y python3-venv ffmpeg
python3 -m venv .venv
.venv/bin/pip install -r tools-versions.txt     # yt-dlp, gallery-dl, curl_cffi đúng bản
```

Vì sao **phải** dùng bản ghim, không lấy bản mới nhất: muốn so với kết quả ở máy nhà thì chỉ được khác **một** thứ (IP). Nếu đổi cả phiên bản yt-dlp, kết quả khác đi sẽ không biết do IP hay do phiên bản.

**c. Chạy thí nghiệm, rồi lặp lại.**

```bash
.venv/bin/python -I extract.py --label aws     # yt-dlp / gallery-dl cho từng link mẫu
.venv/bin/python -I analyze.py --label aws     # đọc kết quả + thử tải 1 KB từ CDN
```

Một lần chạy chưa đủ: bị chặn kiểu "thỉnh thoảng" (rate limit, thử thách chống bot) chỉ lộ ra khi lặp. Mình lặp mỗi mẫu 3 lần, và chạy lại ở máy nhà **cùng ngày** để có mốc so sánh.

## 3. Kết quả

**IP có bị chặn không?** 5/6 loại bài chạy được, ổn định. Riêng **bài ảnh Facebook** bị đòi đăng nhập trên AWS (máy nhà thì được). Nền tảng đối xử khác nhau theo **loại** nội dung, không chặn cả IP.

**URL CDN có gắn IP không?** Lấy URL trên VM, tải từ máy nhà:
- IG / FB / ảnh TikTok: tải được → URL không gắn IP. Sau này trình duyệt có thể tải thẳng từ CDN, không tốn băng thông máy chủ.
- TikTok video: tải được từ máy nhà, **nhưng chỉ khi** gửi kèm `Referer` + cookie mà lượt trích xuất trên VM nhận được. URL không gắn IP mà gắn với cookie. Trình duyệt không tự gửi cookie đó sang tên miền TikTok, và CORS của TikTok chỉ cho `tiktok.com`, nên vẫn phải stream qua server.

Bài học nhỏ: lần thử đầu ra **403** vì mình gửi cookie còn nguyên ngoặc kép (`tt_chain_token="…"`), lỗi Phase 0 đã gặp. Một kết quả "bị chặn" phải loại hết nguyên nhân khác (ở đây là header sai) rồi mới kết luận là do IP.

## 4. Kiến thức vận hành

### IP datacenter và "uy tín IP"
Mỗi IP thuộc một **ASN** (mạng của một tổ chức: VNPT, Amazon, Oracle…). Nền tảng lớn chấm điểm theo ASN: IP nhà mạng dân dụng thường được tin hơn, IP của nhà cung cấp cloud hay bị nghi là bot. Mức nghi khác nhau **theo từng nhà cung cấp và từng vùng**. Vì vậy kết quả trên AWS Singapore **không** nói thay cho Oracle: đổi host là phải chạy lại M22.

### Wheel và kiến trúc arm64
Gói Python có phần viết bằng C (như `curl_cffi`) được phát hành dưới dạng **wheel** đã biên dịch sẵn cho từng kiến trúc (`x86_64`, `aarch64`). Không có wheel cho máy mình thì `pip` phải tự biên dịch (cần trình biên dịch, dễ lỗi). M22 xác nhận cả ba công cụ có wheel `aarch64`, nên Docker image arm64 ở M23 sẽ cài nhanh.

### SSH và Security Group
Security Group của AWS là **tường lửa nằm ngoài máy**: gói tin bị chặn trước khi tới VM. Rule SSH đang chỉ cho IP nhà bạn. Hai hệ quả:
- IP nhà đổi (nhà mạng cấp IP động) → SSH không vào được, phải sửa rule trên console.
- Không thể cho GitHub Actions SSH vào deploy mà không mở cổng 22 rộng ra. Đó là lý do chọn "VM tự kéo bản mới" (D27).

Cách phân biệt nhanh khi kết nối lỗi:
- **`Connection refused`**: gói tin **tới được** máy nhưng không có chương trình nào nghe ở cổng đó. Ví dụ cổng 80 lúc chưa cài Caddy: Security Group đã mở.
- **`Connection timed out`**: gói tin bị **bỏ** dọc đường, thường do tường lửa. Ví dụ cổng 8080: Security Group chặn, đúng ý muốn.

## 5. Sau M22: lỗi link share Facebook (2026-11-30)

> Code: [`src/platform.rs`](../../../src/platform.rs) (`NAVIGATION_HEADERS`, `HttpRedirects::new`), [`tests/platform_test.rs`](../../../tests/platform_test.rs) (`sends_the_headers_of_a_browser_navigation`, `live_facebook_share_links`)

Bạn gửi 6 link `facebook.com/share/…`, cả 6 báo "Không tìm thấy nội dung" sau 0,3 giây. Cách tìm ra nguyên nhân:

1. **0,3 giây là quá nhanh để yt-dlp chạy** → lỗi nằm ở bước trước: mở link rút gọn.
2. Gọi thử bằng `curl` với **đúng** `User-Agent` của app: `400`. Với `User-Agent: Mozilla/5.0` trần: `302` (chuyển hướng bình thường). Vậy Facebook phản ứng với **cách client tự giới thiệu**, không phải với IP.
3. Thử thêm **từng header một** của trình duyệt: chỉ `Sec-Fetch-Mode` hoặc `Sec-Fetch-Site` là đủ để hết `400`.

### Kiến thức web: `Sec-Fetch-*` và "dấu vân tay" không khớp
Trình duyệt hiện đại tự gắn các header `Sec-Fetch-*` vào mọi request để server biết request đến từ đâu: người dùng mở trang (`Mode: navigate`, `Dest: document`), script gọi `fetch()` (`Mode: cors`), ảnh nhúng (`Dest: image`)… Trang web **không** tự đặt được các header này, nên server tin chúng.

App nói "tôi là Chrome" (qua `User-Agent`) mà không có header nào Chrome luôn gửi. Hai tín hiệu mâu thuẫn là dấu hiệu bot rõ nhất, nên Facebook chặn. Một client tự nhận là `Mozilla/5.0` trần thì không mâu thuẫn gì, nên được cho qua. Bài học: **giả làm trình duyệt thì phải giả cho trọn**, hoặc đừng giả.

### Rust: header mặc định cho mọi request
```rust
const NAVIGATION_HEADERS: [(&str, &str); 3] = [
    ("sec-fetch-mode", "navigate"),
    ("sec-fetch-dest", "document"),
    ("sec-fetch-site", "none"),
];

let headers: HeaderMap = NAVIGATION_HEADERS
    .iter()
    .map(|&(name, value)| (HeaderName::from_static(name), HeaderValue::from_static(value)))
    .collect();
let client = reqwest::Client::builder()
    .default_headers(headers)   // gắn vào mọi request của client này
    // …
```
- Mảng `const` có kiểu `[(&str, &str); 3]`: độ dài là một phần của kiểu, sai số phần tử là lỗi biên dịch.
- `|&(name, value)|`: closure nhận `&(&str, &str)` (vì `.iter()` cho tham chiếu), mẫu `&(…)` bóc tham chiếu ra luôn.
- `HeaderName::from_static` đòi tên **chữ thường** và `'static`: chuỗi hằng thoả cả hai, nên không cần xử lý lỗi. Viết `"Sec-Fetch-Mode"` thì chương trình panic lúc chạy.
- `.collect()` thành `HeaderMap` được vì `HeaderMap` cài `FromIterator<(HeaderName, HeaderValue)>`: kiểu đích quyết định `collect` làm gì.

### Bài học về test
Test Phase 1 dùng bộ chuyển hướng **giả** trả `301` cho mọi request, nên không bao giờ thấy Facebook chặn. Giờ có hai lớp:
- Test wiremock **chỉ** chuyển hướng khi có đủ 3 header, còn lại trả `400` như Facebook. Nếu sau này ai xoá header, test đỏ.
- Test thật `live_facebook_share_links` (`cargo test -- --ignored`) gọi Facebook thật. Canary ở M26 cũng sẽ có một link share, vì nền tảng có thể đổi luật bất cứ lúc nào.

## Tự kiểm tra

1. Vì sao thí nghiệm phải dùng đúng phiên bản yt-dlp như ở máy nhà?
2. Kết quả "URL FB tải được từ máy nhà" cho phép làm gì? URL TikTok video cũng không gắn IP, vì sao vẫn không áp được?
3. Cổng 443 trả `Connection refused`, cổng 8080 bị `timed out`. Mỗi trường hợp nói gì về Security Group?
4. Vì sao app tự nhận là Chrome mà thiếu `Sec-Fetch-*` lại bị chặn, còn `User-Agent: Mozilla/5.0` trần thì không?
