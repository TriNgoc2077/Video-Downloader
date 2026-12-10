# Phase 4 — Deploy + vận hành · Kế hoạch

> Trạng thái: **Đã chốt 2026-11-27**, đang làm M22 · Cách làm: (A) từng milestone + ghi chú ([docs/learn-rust/phase-4/](../learn-rust/)), commit thẳng `master` (D16, D17); **dừng sau M22** để quyết định hướng đi (§9 câu 1)
> Dựa trên: [system-design.md](../system-design.md) v0.5 (§13, §15, §16, §17, §18), [phase-0-summary.md](phase-0-summary.md) §6, [phase-3-summary.md](phase-3-summary.md) §6–§8
> **Đổi hướng 2026-12-08 (D29):** chỉ dùng cá nhân, deploy lên **Render free** bằng `Dockerfile` + `render.yaml` (phần cốt lõi của M23), giữ thức bằng UptimeRobot. AWS đã dọn. Phần còn lại của plan này (CI/GHCR, Caddy, canary, 4B) **tạm dừng**, sẽ bàn lại sau.
> **Chốt 2026-12-10 (D36):** phần tạm dừng **bỏ hẳn**; Phase 4 dừng ở mức hoàn thành một phần. Tóm tắt: [phase-4-summary.md](phase-4-summary.md). Sổ tay: [deploy-render.md](../ops/deploy-render.md).
> *(Cũ)* Máy chủ: **AWS EC2 t4g.small** (arm64, 2 vCPU, 1,8 GiB RAM, 24 GB, Ubuntu 24.04, `ap-southeast-1a`), IP `47.128.187.66`, `ssh pastego`. DNS `pastego.site` và `www` đã trỏ về IP này (NS: vclouddns)

## 1. Mục tiêu và phạm vi

Đưa PasteGo lên `https://pastego.site` và **tự vận hành**: build image trên CI, tự deploy, tự kiểm (canary), tự quay về bản cũ khi bản mới hỏng, tự cập nhật yt-dlp, log giữ đúng 7 ngày như trang Quyền riêng tư đã hứa.

Phase 4 chia làm hai phần:

- **4A — Chạy và tự vận hành (làm ngay, M22–M27).** Trang chạy thật trên tên miền nhưng **chưa mời Google vào** (`X-Robots-Tag: noindex`, không gửi sitemap). Dùng để thử thật, chạy 1 tuần, cố tình làm hỏng để thử canary + rollback.
- **4B — Cổng "lên công khai" (làm sau, M28).** Chờ các việc bạn đã dời: người có chuyên môn đọc lại trang pháp lý, Telegram bot, và máy chủ lâu dài (Oracle, hoặc quyết định khác trước khi credit AWS hết hạn 01/2027). Sau đó mới bỏ `noindex`, gửi sitemap, đo Core Web Vitals.

**Vì sao phải có cổng 4B**

- DNS đã trỏ về máy. Khi Caddy xin chứng chỉ, tên miền xuất hiện trong nhật ký chứng chỉ công khai (Certificate Transparency), bot sẽ tự tìm tới dù không ai gửi link. `noindex` giữ cho trang không lên Google trước khi pháp lý và email sẵn sàng.
- Câu hỏi pháp lý số 2 (máy chủ ở nước ngoài, Luật 91 Điều 20) áp cho AWS Singapore y như cho Oracle.

**Thay đổi so với PLAN.md** (sẽ ghi vào PLAN.md khi bạn chốt)

| Trong PLAN.md / system-design | Plan này đề xuất |
|---|---|
| D3: Oracle Cloud là host chính | **Giữ D3**. AWS là host **tạm** cho 4A; thêm sổ tay chuyển host (M27) để đổi sang Oracle chỉ mất vài lệnh |
| §15: GitHub Actions **SSH vào VM** để deploy | **VM tự kéo bản mới** (pull), canary + rollback chạy trên VM (§9 câu 3) |
| §16: cảnh báo qua Telegram / email | Telegram để sau; tạm thời báo qua **GitHub issue** (§9 câu 4) |
| Phase 4: CDN Cloudflare cache HTML | **Bỏ khỏi Phase 4** (§9 câu 6) |
| Phase 4: analytics không cookie | **Dời sang 4B hoặc Phase 5**; 4A chỉ có chỉ số từ log của app (§9 câu 7) |
| §15: push lên `main` | Dùng **`master`** như D17 (§9 câu 5) |

**Không có trong Phase 4**

- Cloudflare proxy / CDN, analytics tự host (xem trên).
- Tiếng Anh, nền tảng mới, proxy dân dụng, chế độ cá nhân → Phase 5. Proxy dân dụng chỉ kéo vào sớm nếu M22 cho thấy IP datacenter bị chặn.
- HSTS preload, IPv6 (subnet AWS hiện chưa có IPv6).

## 2. Điều kiện hoàn thành

### 4A (M22–M27)

| # | Điều kiện | Cách kiểm chứng |
|---|---|---|
| E1 | Có bảng Phase 0 cột **AWS** (IP datacenter) + kết luận URL CDN IG/FB có gắn IP không | `extract.py`/`analyze.py --label aws`; tải URL CDN từ máy nhà; bổ sung vào phase-0-summary |
| E2 | `https://pastego.site` chạy bản build từ CI. `http://` → `https://` và `www` → gốc đều **301**. Chứng chỉ hợp lệ, tự gia hạn | `curl -I` 4 tổ hợp; `openssl s_client` |
| E3 | Trong giai đoạn 4A, mọi phản hồi đều có `X-Robots-Tag: noindex`; cổng 8080 không mở ra ngoài | `curl -I`; quét cổng từ máy nhà |
| E4 | **Log giữ ≤ 7 ngày**, không có IP thật, không có `/dl/<token>`, không có link (gồm cả log của Caddy, kể cả lỗi TLS) | Cấu hình journald; sau khi tạo lưu lượng thử (tải thật, gõ sai, bắt tay TLS hỏng) thì grep IPv4/IPv6, `/dl/`, `/zip/`, `http` trong `journalctl` → 0 dòng |
| E5 | CI xanh mỗi lần push: fmt, clippy, `cargo test`, `node --check`, Playwright. Image `linux/arm64` + `linux/amd64` lên GHCR | GitHub Actions |
| E6 | Push lên `master` → trong ≤ 15 phút bản mới chạy trên VM, **chỉ sau khi** canary trên VM đạt | Dòng thời gian trong log `pastego-update` |
| E7 | **Cố tình làm hỏng** (đẩy một bản có yt-dlp hỏng) → canary trượt, bản cũ vẫn phục vụ, có cảnh báo | Thử thật, ghi kết quả vào summary |
| E8 | Canary mỗi giờ trên VM; trượt 2 lần liên tiếp → cảnh báo | Thử bằng cách chặn tạm một nền tảng (`/etc/hosts` trong container canary) |
| E9 | yt-dlp ra bản mới → tự build, tự deploy (qua canary) mà không ai bấm | Workflow hằng ngày; thử bằng `workflow_dispatch` |
| E10 | **Chạy ổn định 7 ngày** trên VM: không restart ngoài ý muốn, RAM không tăng dần, có chỉ số tỉ lệ thành công theo nền tảng, p95 thời gian phân tích, băng thông/ngày | Script đọc log + `vnstat` |
| E11 | S24 Ultra mở `https://pastego.site`, tải được video 3 nền tảng, cài PWA trên tên miền thật | Bạn thử tay (D24) |
| E12 | Có sổ tay vận hành + tóm tắt | `docs/ops.md`, `phase-4-summary.md` |

### 4B (M28, sau khi đủ điều kiện)

Bỏ `noindex` → gửi sitemap trong Search Console → trang được index, Search Console không lỗi, Core Web Vitals xanh (hoặc "chưa đủ dữ liệu"). Kèm checklist ở [phase-3-summary.md](phase-3-summary.md) §6 còn lại: email gửi thử, ảnh xem trước (Facebook Sharing Debugger, Zalo / Messenger), Rich Results Test.

> **Ai làm gì**: mình viết toàn bộ Dockerfile, cấu hình, workflow, script, và thao tác trên VM qua `ssh pastego`. Phần của bạn ở §8.

## 3. Cấu trúc dự án (phần thêm mới)

```
video-downloader/
├─ Dockerfile                    # multi-stage: build Rust → runtime Debian slim + Python venv (bản ghim) + ffmpeg
├─ .dockerignore
├─ .github/workflows/
│  ├─ ci.yml                     # test + build image arm64/amd64 (runner arm64 thật, không giả lập) → GHCR
│  └─ ytdlp-bump.yml             # hằng ngày: yt-dlp / gallery-dl có bản mới? → commit nâng phiên bản → ci.yml chạy
├─ deploy/
│  ├─ bootstrap.sh               # dựng VM từ đầu, chạy lại không hỏng: swap, Docker, journald 7 ngày, thư mục, TOKEN_KEY
│  ├─ compose.yml                # app + caddy, mạng host, log driver journald
│  ├─ Caddyfile                  # HTTPS, www → gốc, noindex (4A), không log truy cập
│  ├─ pastego-update.{sh,service,timer}   # kéo bản mới → canary trên cổng phụ → đổi bản / giữ bản cũ
│  ├─ pastego-canary.{sh,service,timer}   # mỗi giờ: phân tích + tải 1 MB đầu từng nền tảng
│  ├─ notify.sh                  # cảnh báo: GitHub issue (nay), Telegram (khi có token)
│  └─ app.env.example            # biến môi trường production (không có bí mật)
├─ scripts/
│  ├─ canary.sh                  # dùng chung cho VM và máy local
│  └─ ops-stats.sh               # tỉ lệ thành công, p95, băng thông từ log JSON
└─ docs/
   ├─ ops.md                     # sổ tay vận hành: gỡ bài, đổi khoá token, chuyển host, xem log, khôi phục
   └─ learn-rust/phase-4/        # m22-….md … m27-….md
```

Trên VM (không nằm trong git):

```
/srv/pastego/
├─ app.env          # chmod 600, có TOKEN_KEY (bootstrap tự sinh nếu chưa có)
├─ takedown.txt     # TAKEDOWN_FILE, giữ qua mọi lần deploy
├─ caddy/           # chứng chỉ + khoá ACME (phải giữ, nếu không dễ chạm giới hạn của Let's Encrypt)
└─ state/           # bản đang chạy, bản trước, đếm số lần canary trượt
```

**Code Rust**: dự kiến **không phải sửa** cho 4A. `TRUSTED_PROXIES` chỉ nhận IP (không nhận dải CIDR), nên chạy app và Caddy ở **mạng host**: app nghe `127.0.0.1:8080`, giá trị mặc định `127.0.0.1,::1` dùng được luôn. `noindex` do Caddy gắn, không cần đổi code. Nếu khi làm thấy cần một lệnh nhỏ (ví dụ `pastego healthcheck` cho Docker), sẽ ghi vào "Khi làm".

## 4. Các bước (milestone)

Đánh số tiếp từ Phase 3: **M22–M28**. Mỗi bước kết thúc ở trạng thái chạy được, là **1 commit**, có **1 ghi chú** trong `docs/learn-rust/phase-4/`.

### M22 — Chạy lại Phase 0 trên VM
Rẻ nhất mà trả lời câu hỏi lớn nhất, nên làm trước mọi thứ.
- Trên VM: thêm swap 2 GB, cài `python3-venv`, `ffmpeg`. Cài yt-dlp / gallery-dl / curl_cffi **theo đúng `tools-versions.txt`**, không lấy bản mới nhất. Việc này kiểm luôn rằng cả ba đều có bản cho arm64 (curl_cffi là chỗ dễ thiếu nhất).
- `extract.py --label aws` + `analyze.py --label aws` với bộ link mẫu Phase 0. Kết quả thô nằm trên VM (`out/` bị `.gitignore` vì có URL CDN đã ký), chỉ đưa bảng tổng hợp vào docs.
- **URL CDN có gắn IP không**: phân tích trên VM, tải URL CDN IG/FB/TikTok **từ máy nhà**. Đạt → phương án "tải thẳng từ CDN" (system-design §17) khả thi.
- Kết luận theo từng nền tảng: **chạy được / cần proxy / chặn hẳn**.
- ✅ Bảng thêm cột AWS trong phase-0-summary; system-design §18 cập nhật mức rủi ro "IP datacenter bị chặn".
- **Kết quả M22 quyết định phạm vi canary**: nền tảng nào bị chặn trên AWS thì canary ở host này không kiểm được nền tảng đó (ghi rõ trong summary; E7/E8 thử trên các nền tảng còn chạy). Nếu bị chặn nặng, mình dừng lại bàn với bạn trước khi đi tiếp: proxy dân dụng (`EXTRACT_PROXY_URL` đã có) hay chờ Oracle.
- Lưu ý: IP AWS và IP Oracle có "uy tín" khác nhau. Cột AWS **không thay** cột Oracle; khi chuyển sang Oracle thì chạy lại M22 (một lệnh).

- *Khi làm (M22, 2026-11-27):* chi tiết ở [phase-0-summary.md](phase-0-summary.md) §3.6.
  - VM: swap 2 GB, `python3-venv`, `ffmpeg` 6.1.1 (Ubuntu). yt-dlp / gallery-dl / curl_cffi bản ghim **cài được trên arm64** (có wheel sẵn, không phải build).
  - **5/6 mẫu chạy được trên IP AWS**, ổn định qua 3 lần lặp: TikTok video + ảnh, IG reel + bài ảnh, FB reel. Thời gian 1,2–2,2 s một lượt (nhanh hơn máy nhà).
  - **Bài ảnh Facebook bị đòi đăng nhập** (`AuthRequired` từ gallery-dl, 3/3), ở máy nhà thì được. Trên host này, người dùng dán bài ảnh FB công khai sẽ thấy lỗi "chỉ tải được bài công khai", gây hiểu nhầm.
  - **Không URL CDN nào gắn IP** (tải được từ máy nhà). TikTok video cần thêm `Referer` + cookie của lượt trích xuất (lần thử đầu gửi cookie chưa bỏ ngoặc kép nên ra 403, sửa lại thì 206). Phương án "tải thẳng từ CDN" cho IG / FB khả thi (system-design §17, để dành khi cần giảm băng thông); TikTok video vẫn stream qua server (cookie + CORS).
  - Máy nhà cùng ngày: TikTok video `403` ở lần đầu, chạy lại thì được. IP datacenter không kém IP nhà với TikTok.
  - **Phạm vi canary trên host này**: TikTok video, TikTok ảnh, IG reel, IG bài ảnh, FB reel. **Không** có bài ảnh FB (biết là trượt).
  - **Kết luận: đi tiếp M23**, không cần proxy dân dụng. Việc còn chờ bạn quyết: xử lý bài ảnh FB (bàn khi báo kết quả M22).
  - Thao tác VM: SSH từ máy nhà thỉnh thoảng bị treo lúc kết nối (vài lần trong buổi). Thử lại là được. Đây là lý do thêm để deploy kiểu "VM tự kéo bản mới" (D27), không phụ thuộc SSH.

- *Sau M22 (2026-11-30): link share Facebook + câu báo lỗi.* Bạn gửi thêm 4 link video và 2 link ảnh FB dạng `facebook.com/share/…`.
  - **Lỗi tìm được**: cả 6 link báo "Không tìm thấy nội dung" sau 0,3 s. Bước mở link rút gọn gửi `User-Agent` của Chrome nhưng thiếu `Sec-Fetch-*`; Facebook coi đó là bot và trả `400` (app hiểu thành `NOT_FOUND`). Lỗi làm hỏng **mọi** link `/share/r/`, `/share/v/`, `/share/p/` và `fb.watch`, ở cả máy nhà lẫn AWS. Test Phase 1 không bắt được vì dùng bộ chuyển hướng giả.
  - **Sửa**: `HttpRedirects` gửi thêm `Sec-Fetch-Mode: navigate`, `Sec-Fetch-Dest: document`, `Sec-Fetch-Site: none` (như trình duyệt khi người dùng dán link vào thanh địa chỉ). TikTok rút gọn vẫn chạy. Test: wiremock chỉ chuyển hướng khi có đủ 3 header; test thật `live_facebook_share_links` (`--ignored`).
  - **Kết quả**: 4/4 video chạy trọn trên app thật ở máy nhà (SD, HD, HD ghép 1080p–1440p, `Range`). Trên AWS: link share mở được (với header mới), yt-dlp lấy được 9–11 định dạng, tải từ CDN `206`. Ảnh: 1/2 ở máy nhà (bài `story.php` không tìm thấy), 0/2 trên AWS (đòi đăng nhập). Bạn chốt: ảnh FB **không cần** tải được.
  - **Câu báo lỗi** `PRIVATE_OR_LOGIN_REQUIRED`: tiêu đề "Không tải được bài viết này." (app không phân biệt được bài riêng tư thật với bài công khai mà Facebook đòi đăng nhập trên IP máy chủ). Gợi ý: "Bài có thể ở chế độ riêng tư hoặc chỉ xem được khi đăng nhập. PasteGo chỉ tải được bài công khai."; với link Facebook thêm "Với bài ảnh Facebook, bạn có thể lưu ảnh ngay trong ứng dụng Facebook." FAQ `#bai-rieng-tu` và trang `/tai-video-facebook` (mục ảnh) viết lại theo.
  - **Canary (M26)** phải có ít nhất một link `facebook.com/share/…`, để lần sau Facebook đổi cách mở link là biết ngay.
  - Lúc chạy lại bộ mẫu Phase 0 ở máy nhà: TikTok video `403` ở 2/3 lượt, **cả bản cũ lẫn bản mới** (link đầy đủ, không qua bước mở link rút gọn). IP nhà chập chờn với TikTok, không liên quan tới sửa đổi này; trên AWS ngày 27 thì 3/3.
  - Email `contact@pastego.site`: hộp thư thật ở nhà cung cấp tên miền, bạn đã nhận được thư gửi thử (**xong**). Telegram: để sau; cảnh báo vẫn qua GitHub issue (M26).

### M23 — Docker image
- `Dockerfile` hai stage:
  - **build**: `rust:1.97-slim-trixie`, `cargo build --release --locked`. Cache dependency (dựng crate trước, mã nguồn sau) để build lại nhanh.
  - **runtime**: `debian:trixie-slim` + `python3` + venv `/opt/tools` cài từ `tools-versions.txt` + `ffmpeg` + `ca-certificates`. Binary ở `/usr/local/bin/pastego`, `YTDLP_PATH`/`GALLERYDL_PATH` trỏ vào venv.
- Chạy bằng **user không phải root**, hệ thống file gốc **chỉ đọc**, `/tmp` là tmpfs. Trùng với lời hứa "không lưu file": container không ghi được xuống đĩa.
- Nhãn image: commit, phiên bản yt-dlp / gallery-dl (để log và canary biết đang chạy bản nào).
- Kiểm tra sức khoẻ: `/healthz` (cần một cách gọi HTTP trong image: dùng Python có sẵn, hoặc lệnh con nhỏ của binary; chốt khi làm).
- ✅ Build `amd64` trên máy local, chạy container: `/readyz` 200; `scripts/e2e-live.sh` chạy với container (3 nền tảng, có HD ghép và ZIP); container không có file mới sau khi tải (`docker diff`). Ghi kích thước image (mục tiêu < 400 MB).

### M24 — CI trên GitHub Actions + GHCR
Cần bạn đồng ý **push lần đầu** lên repo công khai (§9 câu 5).
- `ci.yml`, chạy khi push lên `master` và khi mở PR:
  - **test**: `cargo fmt --check`, `clippy -D warnings`, `cargo test`, `node --check`, Playwright (`android` + `iphone` + `desktop`).
  - **image**: build trên runner **arm64 thật** (`ubuntu-24.04-arm`, miễn phí cho repo công khai) và runner amd64, rồi gộp thành một tag đa kiến trúc. Không dùng QEMU (build Rust giả lập rất chậm).
  - Đẩy lên `ghcr.io/tringoc2077/pastego` với tag `sha-<commit>` và `master`. Package đặt **public** để VM kéo không cần token.
  - Cache build (`type=gha`).
- Kiểm repo trước khi push: lịch sử không có bí mật (đã quét: không có `.env`, khoá, token; `spikes/**/out/` chưa bao giờ được commit). **Còn một việc của bạn**: 31 commit đang mang email công ty (§9 câu 5).
- ✅ Push → CI xanh; `docker pull` trên VM chạy được image arm64.

### M25 — Lên VM: Caddy, HTTPS, log 7 ngày
- `deploy/bootstrap.sh` (chạy lại nhiều lần không hỏng):
  - swap 2 GB; Docker Engine + compose plugin (repo chính thức của Docker); `unattended-upgrades` bật.
  - journald: `MaxRetentionSec=7day` + `MaxFileSec=1day` (file log xoay hằng ngày, nên file quá 7 ngày bị xoá thật; giới hạn theo dung lượng của driver `json-file` không bảo đảm số ngày).
  - Tạo `/srv/pastego/`, sinh `TOKEN_KEY` nếu chưa có (`openssl rand -base64 32`), chmod 600.
- `compose.yml`: `app` + `caddy`, `network_mode: host`, `logging: driver: journald`, `restart: unless-stopped`, app nghe `127.0.0.1:8080`.
- `app.env` production: `PUBLIC_BASE_URL=https://pastego.site`, `LOG_FORMAT=json`, `RUST_LOG=info`, `TAKEDOWN_FILE=/data/takedown.txt`, **không** có `LOG_CLIENT_IP`. Giới hạn đồng thời chỉnh cho 2 GB RAM: đề xuất `EXTRACT_MAX_CONCURRENCY=3`, `FFMPEG_MAX_CONCURRENCY=2`; đo lại bằng `scripts/load-test.sh` trên VM rồi chốt.
- `Caddyfile`:
  - `pastego.site` → `reverse_proxy 127.0.0.1:8080`, `flush_interval -1` (stream video ngay, không gom bộ đệm).
  - `www.pastego.site` → `redir https://pastego.site{uri} permanent`. HTTP → HTTPS là mặc định của Caddy.
  - **Không** có chỉ thị `log` trong site, nên không có log truy cập. Log của chính Caddy đặt mức `ERROR`; vẫn kiểm bằng grep (E4) vì lỗi bắt tay TLS có thể in IP.
  - `header X-Robots-Tag "noindex"` (bỏ ở 4B). HSTS: `max-age` ngắn (1 ngày) ở 4A, tăng ở 4B.
  - Không bật `encode`: app đã nén có chọn lọc (không nén video).
  - Lần đầu xin chứng chỉ qua máy chủ **staging** của Let's Encrypt, đúng rồi mới đổi sang thật.
- Deploy tay lần đầu: `docker compose pull && up -d`.
- ✅ E2, E3, E4; `/readyz` 200 qua tên miền; tải một file lớn (≥ 300 MB) qua Caddy không đứt; bạn thử trên S24 (E11).

### M26 — Tự deploy, canary, rollback, tự cập nhật yt-dlp
- **`pastego-update`** (systemd timer, 5 phút một lần):
  1. Hỏi GHCR digest của tag `master`. Trùng bản đang chạy → dừng.
  2. Chạy bản mới ở **cổng phụ `127.0.0.1:8081`** (cùng `app.env`).
  3. `canary.sh` gọi vào cổng phụ: `/readyz`, phân tích + tải 1 MB đầu link mẫu của từng nền tảng còn chạy được (theo M22).
  4. Đạt → thay bản trên 8080 (vài giây gián đoạn, chấp nhận ở quy mô này), kiểm lại `/readyz`, lưu digest cũ làm "bản trước". Trượt → xoá bản mới, giữ bản cũ, cảnh báo.
  5. Bản mới hỏng ngay sau khi đổi → tự về "bản trước".
- **`pastego-canary`** (mỗi giờ): canary vào bản đang chạy. Trượt **2 lần liên tiếp** → cảnh báo; đạt lại → báo đã khỏi.
- **`notify.sh`**: mở GitHub issue (nhãn `canary`) bằng token chỉ có quyền issues trên repo này. GitHub gửi email cho bạn. Có sẵn chỗ cho Telegram: điền token là chạy.
- **`ytdlp-bump.yml`** (hằng ngày + bấm tay): so `tools-versions.txt` với PyPI; có bản mới → bot commit nâng phiên bản lên `master` → `ci.yml` build → VM tự kéo và canary như mọi bản khác. Bấm tay có lựa chọn bản nightly của yt-dlp để vá gấp.
- system-design §15/§16 vẽ lại theo cách "VM tự kéo" (ADR mới).
- ✅ E6; E7 (đẩy một bản cố tình hỏng, ví dụ trỏ yt-dlp sai → canary trượt → bản cũ vẫn chạy → có issue); E8; E9.

### M27 — Chỉ số, sổ tay vận hành, chạy 7 ngày
- `scripts/ops-stats.sh`: đọc log JSON trong journald → tỉ lệ thành công theo nền tảng, p95 thời gian phân tích, mã lỗi hay gặp; `vnstat` cho băng thông ra/ngày (theo dõi chi phí egress của AWS).
- `docs/ops.md`:
  - gỡ bài (email → kiểm → `takedown-key.sh` → thêm dòng → trả lời);
  - đổi `TOKEN_KEY` (đưa khoá cũ vào `TOKEN_KEY_PREVIOUS`);
  - xem log, quay về bản trước bằng tay;
  - **chuyển host** (AWS → Oracle): `bootstrap.sh` trên VM mới, chép `app.env` + `takedown.txt` + `caddy/`, chạy lại M22, đổi DNS, tắt máy cũ. Hạn chót: **trước khi credit AWS hết (01/2027)**.
- Bắt đầu đếm 7 ngày từ khi M26 xong. Mỗi ngày mình đọc chỉ số một lần (hoặc khi bạn nhắn). Có sự cố thì ghi vào summary.
- ✅ E10, E12 (phần 4A). Viết `phase-4-summary.md` phần 4A.

### M28 — Lên công khai (4B, khi đủ điều kiện ở §8)
- Bỏ `X-Robots-Tag: noindex`, tăng HSTS; trang Quyền riêng tư sửa theo kết quả người đọc lại pháp lý (và theo host, nếu đã chuyển).
- Search Console (Domain, xác minh DNS TXT) → gửi sitemap; Rich Results Test; Facebook Sharing Debugger, Zalo / Messenger.
- Telegram thay / thêm vào GitHub issue.
- ✅ Điều kiện 4B ở §2. Cập nhật summary.

## 5. Chiến lược test

- **Trên máy local**: build image amd64 + `e2e-live.sh` với container (M23); `deploy/*.sh` kiểm bằng `bash -n` + `shellcheck` trong CI.
- **CI**: toàn bộ test Rust + Playwright như Phase 3, chạy trước khi build image. Test mạng thật (`#[ignore]`) **không** chạy trên runner (IP của GitHub khác IP VM).
- **Trên VM**: canary là bài test thật. Thêm các lần thử cố tình làm hỏng (E7, E8) và grep log (E4).
- **Từ bên ngoài**: `curl -I` các tổ hợp http / https / www, quét cổng từ máy nhà, Lighthouse chạy lại trên `https://pastego.site`, Claude in Chrome / S24 cho phần thử tay.

## 6. Ghi chú học (D16)

`docs/learn-rust/phase-4/`, một bài mỗi milestone. Phase này chủ yếu là **vận hành**, ít Rust (§9 câu 2):
- Docker nhiều stage, image cho nhiều kiến trúc, container chỉ đọc.
- Reverse proxy, TLS / ACME (Let's Encrypt), Certificate Transparency, `noindex` và HSTS.
- systemd service / timer, journald.
- GitHub Actions, GHCR, cách "VM tự kéo bản mới" so với "CI đẩy qua SSH".
- Canary, blue/green, rollback.

## 7. Rủi ro trong Phase 4

| Rủi ro | Giảm thiểu |
|---|---|
| IP AWS bị IG / FB chặn | Biết ngay ở M22, trước khi tốn công Docker; phương án: proxy dân dụng chỉ cho bước phân tích, hoặc chờ Oracle |
| Credit AWS hết / egress tốn tiền | Không đưa người dùng thật vào ở 4A (`noindex`); `vnstat` + AWS Budget; sổ tay chuyển host có hạn chót |
| IP công khai đổi sau khi stop / start máy (nếu không phải Elastic IP) | Bạn kiểm (§8); nếu chưa có thì gắn Elastic IP trước M25 |
| IP nhà đổi → SSH bị chặn bởi Security Group | Bạn sửa rule "My IP" trên console; VM tự kéo bản mới nên deploy không phụ thuộc SSH |
| 2 GB RAM không đủ khi nhiều lượt cùng lúc | swap; giảm giới hạn đồng thời; đo bằng `load-test.sh` trên VM (M25) |
| Log Caddy / Docker vẫn chứa IP | Grep thật sau khi có lưu lượng (E4), không chỉ tin cấu hình |
| Xin chứng chỉ sai nhiều lần → Let's Encrypt chặn tạm | Dùng staging trước; giữ thư mục `caddy/` |
| Bản yt-dlp mới hỏng một nền tảng | Canary trên cổng phụ trước khi đổi bản; bản cũ vẫn chạy |
| Repo công khai làm lộ thông tin | Đã quét lịch sử; `app.env` chỉ nằm trên VM; email trong commit: §9 câu 5 |

## 8. Việc ngoài code (bạn làm)

**Trước M25**
- [x] `47.128.187.66` là **Elastic IP** (bạn xác nhận 2026-11-27).
- [x] Security Group: **80 / 443 đã mở**, 8080 bị chặn (mình kiểm từ máy nhà 2026-11-27). SSH 22 giữ "My IP".
- [x] **AWS Budgets**: cảnh báo ở **$20 và $49** (bạn đặt 2026-11-27).

**Trước M24**
- [x] Trả lời §9 câu 5: đã push, commit dùng email noreply của GitHub.

**Trước M26**
- [~] *Bỏ (D36, không còn canary trên VM).* Tạo **fine-grained token** GitHub chỉ có quyền *Issues: Read and write* trên repo `Video-Downloader`, gửi qua cách an toàn. Mình sẽ hướng dẫn và tự đặt vào `/srv/pastego/app.env` trên VM, không đưa vào git hay chat log. (Nếu chọn cách cảnh báo khác ở §9 câu 4 thì bỏ qua.)

**Trong 7 ngày chạy thử**
- [ ] Thử tay trên S24 với tên miền thật (E11), cài lại PWA từ `https://pastego.site`. *(Chuyển sang danh sách "Còn lại" của Phase 5, trên Render.)*
- [x] *(Tuỳ chọn)* UptimeRobot gọi `/healthz` mỗi 5 phút: làm trên Render (D29).

**Trước 4B (đã dời, không chặn 4A)**
- [x] `contact@pastego.site` nhận được thư (bạn gửi thử, 2026-11-30).
- [~] *Bỏ (D36): không lên công khai.* Người có chuyên môn đọc lại trang pháp lý (3 câu hỏi ở phase-3-summary §7).
- [~] *Bỏ (D36).* Telegram bot (token + chat id).
- [x] Tài khoản Oracle, hoặc quyết định host lâu dài: **Render** (D29, D36).

## 9. Quyết định đã chốt (2026-11-27)

Câu 1, 2 chốt theo ý bạn; câu 3–8 chốt theo đề xuất.

| # | Câu hỏi | Chốt |
|---|---|---|
| 1 | Chạy liền M22–M27 hay dừng sau từng milestone? | **Dừng sau M22**: biết IP AWS có bị chặn không rồi mới cùng quyết định hướng đi và cách chạy M23–M27. Vẫn dừng khi cần bạn: push GitHub, token, thử S24 |
| 2 | Ghi chú học cho Phase 4 | Có, và **đầy đủ về DevOps**: mỗi bài giải thích quy trình vận hành mình làm trong milestone đó (vì sao làm, các bước, cách tự làm lại, cách kiểm), không chỉ khái niệm (§6). Áp dụng từ M23 nếu M22 cho thấy đi tiếp được; M22 có bài ngắn |
| 3 | Cách deploy | **VM tự kéo bản mới** (timer 5 phút). Lý do: SSH chỉ mở cho IP nhà; muốn CI đẩy qua SSH thì phải mở cổng 22 cho toàn bộ dải IP của GitHub. Canary cũng phải chạy trên VM. Đánh đổi: chậm hơn tối đa 5 phút, logic rollback nằm trên VM |
| 4 | Cảnh báo khi chưa có Telegram | **GitHub issue** (bạn nhận email, không cần app mới). Cách khác: ntfy.sh (thông báo đẩy về điện thoại, không cần tài khoản, nhưng ai biết tên topic thì đọc được) hoặc chưa cảnh báo, chỉ ghi log |
| 5 | Push lên GitHub | Repo `TriNgoc2077/Video-Downloader` công khai và **đang trống**. Nhánh: giữ **`master`** (D17), CI chạy theo `master`. **Email**: cả 31 commit mang `ngoccnt@aipower.com.vn` (email công ty), sẽ hiện công khai. Đề xuất: đổi sang email noreply của GitHub **trước** lần push đầu (viết lại lịch sử lúc này an toàn vì chưa ai có bản sao), và đặt `git config user.email` cho repo này. Hoặc giữ nguyên nếu bạn không ngại |
| 6 | Cloudflare | **Không dùng** ở Phase 4. NS đang ở vclouddns; proxy qua Cloudflare thì Cloudflare thấy IP người dùng (phải sửa trang Quyền riêng tư); điều khoản của gói free với việc stream video lớn qua proxy chưa kiểm. Trang HTML đã nhỏ (~30 KB) và có `ETag`, máy chủ ở Singapore gần Việt Nam |
| 7 | Analytics | **Dời**. Umami / Plausible cần thêm database, nặng với 2 GB RAM. 4A dùng chỉ số từ log (M27); 4B có Search Console cho lượt tìm kiếm |
| 8 | Giới hạn đồng thời trên 2 GB | Bắt đầu `EXTRACT_MAX_CONCURRENCY=3`, `FFMPEG_MAX_CONCURRENCY=2`, đo ở M25 rồi chốt |
