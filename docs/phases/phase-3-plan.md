# Phase 3 — Trang pháp lý + nền tảng SEO · Kế hoạch

> Trạng thái: **Xong ở máy local** (2026-11-25; chạy liền M17–M21) · Tóm tắt: [phase-3-summary.md](phase-3-summary.md) · Cách làm: (A) từng milestone + ghi chú học ([docs/learn-rust/phase-3/](../learn-rust/)), commit thẳng `master` (D16, D17)
> Dựa trên: [system-design.md](../system-design.md) v0.4 (§10, §12, §13, §16, §18), [phase-2-summary.md](phase-2-summary.md) §6–§7
> Tên miền: **pastego.site** · Email liên hệ: **contact@pastego.site** (chốt 2026-11-25)

## 1. Mục tiêu và phạm vi

Trang có đủ **nền tảng để lên Google**: mỗi trang có tiêu đề, mô tả, canonical, ảnh chia sẻ; có `sitemap.xml` + `robots.txt`; có **trang theo từng nền tảng** cho người tìm "tải video tiktok"…; có **FAQ**; và có đủ **trang pháp lý** (điều khoản, quyền riêng tư, bản quyền, liên hệ, tuyên bố không liên kết) để vận hành công khai. Phase này vẫn chạy local; deploy thật ở Phase 4.

**Có trong Phase 3**

- **Nền SEO chung**: canonical tuyệt đối (`PUBLIC_BASE_URL`), Open Graph + Twitter card, ảnh OG 1200×630, schema.org (`WebApplication` ở trang chủ, `BreadcrumbList` ở trang con), `robots.txt`, `sitemap.xml`, footer có liên kết nội bộ. Danh sách trang **một nguồn duy nhất** (sitemap, footer, test cùng đọc).
- **Trang pháp lý**: `/dieu-khoan-su-dung`, `/chinh-sach-quyen-rieng-tu`, `/ban-quyen` (quy trình gỡ nội dung), `/lien-he`; dòng **không liên kết với Meta / TikTok** ở footer mọi trang.
- **Danh sách gỡ** (takedown): bài đã nhận yêu cầu gỡ hợp lệ thì không phân tích / tải được nữa (lời hứa của trang Bản quyền phải có code đứng sau). Gỡ theo **từng bài**; server tự đọc lại file khi có thay đổi, không cần khởi động lại.
- **Trang dựng sẵn + `ETag`**: trang tĩnh dựng một lần lúc khởi động, trình duyệt quay lại chỉ nhận `304` (tương đương SSG ở quy mô này).
- **Log khớp với chính sách quyền riêng tư**: không còn IP thô trong log (đang có ở `limits.rs`), đúng như system-design §16 đã ghi.
- **Landing page theo nền tảng**: `/tai-video-tiktok`, `/tai-video-instagram`, `/tai-video-facebook` (slug chốt sau khi nghiên cứu từ khoá ở M19). Mỗi trang có **công cụ dán link** (giống trang chủ) + hướng dẫn riêng + câu hỏi riêng của nền tảng đó.
- **FAQ** `/cau-hoi-thuong-gap`: câu hỏi thật (lưu vào Ảnh trên iPhone, vì sao bài riêng tư không tải được, HD ghép là gì, ZIP mở thế nào…).

**Không có (để phase sau)**

- **Được Google index, Search Console không lỗi, Core Web Vitals thật** → chuyển sang **cuối Phase 4**, vì cần trang đã chạy trên `https://pastego.site` (chốt 2026-11-25, xem §2).
- Chuyển `www` → tên miền gốc, HTTPS, Caddy → Phase 4.
- Analytics (Umami / Plausible tự host) → Phase 4; khi bật thì **cập nhật trang Quyền riêng tư** cùng commit.
- Tiếng Anh, `hreflang` → Phase 5. Site một ngôn ngữ không cần `hreflang`; `lang="vi"` + `og:locale=vi_VN` là đủ.
- Blog / bài viết dài, backlink, quảng cáo.

## 2. Điều kiện hoàn thành

PLAN.md ghi *"trang được index, Search Console không lỗi, Core Web Vitals xanh"*. Cả ba **chỉ đo được khi trang đã chạy thật** trên tên miền, nên chuyển sang điều kiện của Phase 4 (cập nhật PLAN.md cùng plan này). Phase 3 xong khi mọi thứ **sẵn sàng để index** và đo được ở máy local:

| # | Điều kiện | Cách kiểm chứng |
|---|---|---|
| E1 | Có đủ trang: 4 trang pháp lý, FAQ, 3 landing page; mỗi trang được dẫn tới từ footer hoặc trang chủ (không có trang "mồ côi") | Test Rust trên danh sách trang + Playwright bấm theo mọi link nội bộ (đều 200) |
| E2 | Mỗi trang index được có: `<title>` riêng (≤ 60 ký tự), description riêng (70–160 ký tự), **đúng một** `<h1>`, canonical = `PUBLIC_BASE_URL` + đường dẫn, OG (`og:title`, `og:description`, `og:url`, `og:image`, `og:locale`), JSON-LD hợp lệ | Test Rust đọc HTML thật của từng trang |
| E3 | `robots.txt` chặn `/api/`, `/dl/`, `/zip/`, `/thumb/`, `/share` và trỏ tới sitemap; `sitemap.xml` liệt kê **đúng** các trang index được (không có `/share`, `/offline`, trang lỗi) | Test Rust + parse XML |
| E4 | **Lighthouse mobile ≥ 95** cả 4 nhóm trên **mọi** trang index được (SEO nhắm 100); trang có công cụ dán ≤ 60 KB truyền tải | `scripts/lighthouse.sh` (trung vị 3 lần) |
| E5 | Nội dung pháp lý **khớp với cách hệ thống chạy thật**: mỗi câu cam kết ("không lưu file", "không ghi link vào log", "không cookie"…) có dòng code / test tương ứng | Bảng đối chiếu trong summary; test log không chứa IP / link |
| E6 | Danh sách gỡ hoạt động: bài trong danh sách → `/api/resolve` trả `451 CONTENT_REMOVED`, giao diện báo lỗi rõ | Test Rust + Playwright |
| E7 | Chất lượng: `cargo fmt --check`, `clippy -D warnings`, `cargo test`, `node --check`, Playwright (`android` + `iphone` + `desktop`) xanh; 0 vi phạm CSP trên trang mới | Lệnh |
| E8 | Có tài liệu tóm tắt | `docs/phases/phase-3-summary.md` |

> **Ai làm gì**: mình làm toàn bộ code, nội dung, test. Phần của bạn ở §8 (email chuyển tiếp, xác minh Search Console bằng DNS nếu muốn làm sớm, nhờ người có chuyên môn đọc lại nội dung pháp lý).

## 3. Cấu trúc dự án (phần thêm mới)

```
video-downloader/
├─ templates/
│  ├─ base.html                  # + canonical, OG/Twitter, JSON-LD, footer điều hướng + dòng không liên kết
│  ├─ _tool.html                 # ô dán + kết quả, tách từ home.html để landing page dùng lại
│  ├─ landing.html               # khung chung 3 landing page (nội dung riêng truyền vào)
│  ├─ faq.html
│  └─ legal/ terms.html, privacy.html, copyright.html, contact.html
├─ static/
│  └─ og/og-default.png          # 1200×630, vẽ bằng Chrome headless như icon
├─ src/
│  ├─ site.rs                    # danh sách trang (đường dẫn, tiêu đề, mô tả, index được?, ngày cập nhật) — một nguồn
│  ├─ routes/seo.rs              # /robots.txt, /sitemap.xml
│  ├─ routes/pages.rs            # + handler trang mới; Layout nhận thông tin site từ Config
│  ├─ page_cache.rs              # trang tĩnh dựng sẵn lúc khởi động + ETag / 304
│  └─ takedown.rs                # danh sách gỡ: đọc file lúc khởi động, tự đọc lại khi file đổi, tra theo (nền tảng, id)
├─ scripts/make-icons.sh         # + ảnh OG
├─ tests/
│  ├─ seo_test.rs                # canonical, meta, JSON-LD, sitemap, robots, liên kết nội bộ
│  ├─ takedown_test.rs
│  └─ ui/specs/pages.spec.js     # trang mới: CSP, giao diện tối, công cụ dán trên landing page, bấm mọi link
└─ docs/learn-rust/phase-3/      # m17-….md … m21-….md
```

**Thư viện mới**: không cần. XML của sitemap dựng bằng `format!` (đường dẫn do mình đặt, chỉ có ký tự ASCII; vẫn escape `&<>"'` cho chắc), JSON-LD bằng `serde_json` + `script_json` đã có, `url` đã có để kiểm `PUBLIC_BASE_URL`.

## 4. Các bước (milestone)

Đánh số tiếp từ Phase 2: **M17–M21**. Mỗi bước kết thúc ở trạng thái **build + test xanh**, là **1 commit**, có **1 bài ghi chú** trong `docs/learn-rust/phase-3/` và dừng để bạn xem trước khi sang bước tiếp.

### M17 — Nền SEO chung: danh sách trang, canonical, OG, robots, sitemap
- `Config`:
  - `PUBLIC_BASE_URL` được kiểm lúc khởi động: phải là URL tuyệt đối `http(s)`, không có đường dẫn / query. Cắt `/` ở cuối.
  - Bản release mà vẫn dùng `http://localhost…` thì log `warn` (quên cấu hình khi deploy).
  - `CONTACT_EMAIL` mặc định đổi thành `contact@pastego.site` (cả `.env.example`).
  - `OPERATOR_NAME` (mặc định `PasteGo`): tên bên vận hành trên trang pháp lý. Đổi sang tên thật chỉ cần sửa biến này (M18 dùng).
- `src/site.rs`: mảng `const` mô tả mọi trang công khai (đường dẫn, tiêu đề, mô tả, `indexable`, ngày cập nhật nội dung).
  - Handler, footer, sitemap và test cùng đọc mảng này.
  - Thêm trang mà quên sitemap → test đỏ.
- `Layout` có thêm: canonical, URL ảnh OG tuyệt đối, email liên hệ. Page handler đọc `State<AppState>` (lần đầu trang cần cấu hình).
- `base.html`:
  - `<link rel="canonical">`.
  - `og:type`/`title`/`description`/`url`/`image`/`locale`/`site_name`, `twitter:card=summary_large_image`.
  - Block `jsonld`.
  - Footer có nhóm liên kết (Hướng dẫn, FAQ, Điều khoản, Quyền riêng tư, Bản quyền, Liên hệ) + dòng không liên kết.
  - Liên kết trang chưa làm thì chưa hiện: footer chỉ vẽ trang có trong danh sách.
- Trang chủ: JSON-LD `WebApplication` (tên, URL, `applicationCategory: MultimediaApplication`, `operatingSystem: Any`, `offers` giá 0 VND, `inLanguage: vi`). **Không** bịa đánh giá / số người dùng.
- `/robots.txt` (`text/plain`) và `/sitemap.xml` (`application/xml`, `<lastmod>` lấy từ ngày cập nhật trong danh sách trang): dựng lúc khởi động, `Cache-Control: public, max-age=3600`.
- **Trang dựng sẵn + `ETag`** (`src/page_cache.rs`):
  - Nội dung các trang không phụ thuộc request (trang chủ, hướng dẫn cài, `/offline`, sau này trang pháp lý / landing / FAQ) được dựng **một lần lúc khởi động** thành bytes trong bộ nhớ, `ETag` = hash nội dung.
  - Request có `If-None-Match` khớp → `304 Not Modified`, không gửi lại thân trang. Vẫn giữ `Cache-Control: no-cache` (luôn hỏi lại server để bản build mới tới ngay).
  - `/share` (có link điền sẵn) và trang lỗi vẫn dựng theo từng request.
  - Không dùng service worker trả trang cũ trước: trang cũ có thể trỏ tới file JS đã bị xoá sau khi deploy → hỏng trang.
  - Cache HTML ở CDN (Cloudflare) gần người dùng → Phase 4.
- Ảnh OG 1200×630: logo + "Dán link, lưu video." trên nền gradient thương hiệu, vẽ bằng `make-icons.sh` (Chrome headless). Phục vụ qua `/static` có hash.
- ✅ Test:
  - Canonical tuyệt đối và đúng đường dẫn; đổi `PUBLIC_BASE_URL` → canonical, sitemap, OG đổi theo; trong template không có tên miền viết cứng.
  - `robots.txt` đúng nội dung; sitemap parse được, đúng tập trang; `/share`, `/offline` vẫn `noindex` và không có trong sitemap.
  - Config từ chối `PUBLIC_BASE_URL` sai (`pastego.site` thiếu `https://`, có `/path`).
  - Trang dựng sẵn: có `ETag`; gửi lại `If-None-Match` đúng → `304` không có thân; sai → `200`; `/share` không có `ETag`.

- *Khi làm (M17):*
  - Route của mọi trang trong danh sách được **dựng từ chính danh sách** (`fold` trong `build_app`); route viết tay thì test `every_hand_written_route_is_known` đòi phải có trong danh sách hoặc trong danh sách đường dẫn máy (advisor đề xuất kiểm hai chiều).
  - Trang `noindex` (`/share`, `/offline`, trang lỗi) **không** có canonical / OG / JSON-LD (advisor: `noindex` + canonical là tín hiệu ngược nhau).
  - `BreadcrumbList` có ở mọi trang con indexable, và breadcrumb **hiện trên trang** (dữ liệu có cấu trúc phải khớp thứ người xem thấy).
  - Footer nhóm "Trợ giúp" (hướng dẫn cài, FAQ) và "Thông tin" (pháp lý); tiêu đề cột là `<p>`, không phải heading, để không làm rối thứ tự heading của trang.
  - Ảnh OG vẽ từ `static/og/og.svg` (font Noto Sans có trên máy; đã mở PNG kiểm dấu tiếng Việt). 275 KB, chấp nhận (chỉ app xem trước link tải).
  - Playwright và `lighthouse.sh` đặt `PUBLIC_BASE_URL` trùng cổng test; Playwright đặt luôn `CONTACT_EMAIL`/`OPERATOR_NAME` để không phụ thuộc `.env` local.
  - Lighthouse: `/` và `/huong-dan-cai-dat` đều 100/100/100/100 (29,6 KB / 29,1 KB).

### M18 — Trang pháp lý + danh sách gỡ + log không có IP
- **Bốn trang**, viết từ cách hệ thống chạy thật (đọc lại code trước khi viết từng câu), mỗi trang có "Cập nhật lần cuối". Tên bên vận hành lấy từ `OPERATOR_NAME` (mặc định "PasteGo" + email):
  - **Điều khoản sử dụng** (`/dieu-khoan-su-dung`):
    - Chỉ dùng cho nội dung công khai; người dùng tự chịu trách nhiệm về quyền với nội dung tải về.
    - Cấm dùng tự động / quá mức (khớp rate limit).
    - Không bảo đảm dịch vụ luôn chạy; nền tảng có thể đổi cách hoạt động.
    - Có thể thay đổi điều khoản; luật áp dụng: Việt Nam.
  - **Chính sách quyền riêng tư** (`/chinh-sach-quyen-rieng-tu`), các ý chính:
    - Không tài khoản, không cookie, không lưu file tải về (stream thẳng).
    - Link dán vào không ghi vào log; log chỉ có IP đã băm, **giữ tối đa 7 ngày** (Phase 4 cấu hình xoay vòng log cho đúng con số này).
    - `localStorage` chỉ lưu lựa chọn giao diện sáng/tối.
    - **Thumbnail tải thẳng từ CDN của Meta / TikTok** nên máy chủ của họ thấy IP người xem (đã tắt Referer).
    - Chưa có analytics (khi thêm ở Phase 4 sẽ cập nhật trang này).
    - Quyền của người dùng, liên hệ `contact@pastego.site`.
    - Căn cứ: **Luật Bảo vệ dữ liệu cá nhân số 91/2025/QH15** (hiệu lực 01/01/2026) và **Nghị định 356/2025/NĐ-CP** hướng dẫn luật (cùng hiệu lực). Cả hai đã kiểm là đang có hiệu lực (2026-11-25). Khi viết sẽ đọc từng điều liên quan trong văn bản gốc, không dựa vào trí nhớ.
  - **Bản quyền** (`/ban-quyen`):
    - PasteGo không lưu trữ hay phân phối lại nội dung, nhưng vẫn nhận yêu cầu gỡ.
    - Yêu cầu cần gửi kèm: link bài, chứng minh quyền, thông tin liên hệ, cam kết trung thực (theo mẫu DMCA, áp dụng cho cả chủ sở hữu ở Việt Nam).
    - Thời gian phản hồi: **trong 5 ngày làm việc**; kết quả: **bài đó** bị chặn trên PasteGo (gỡ theo từng bài, chưa chặn cả tài khoản).
    - Ghi rõ: muốn gỡ bài **khỏi nền tảng** thì phải báo cho nền tảng đó.
  - **Liên hệ** (`/lien-he`): email (`mailto:`), nêu loại yêu cầu nào gửi kèm gì. Không có form: tránh spam và không cần backend.
- **Tuyên bố không liên kết** (footer mọi trang + đầu mỗi landing page): "PasteGo là dịch vụ độc lập, không liên kết với Meta (Facebook, Instagram) hay TikTok / ByteDance. Các tên này là nhãn hiệu của chủ sở hữu."
- **Danh sách gỡ** `src/takedown.rs`:
  - File văn bản `TAKEDOWN_FILE` (mặc định không có), mỗi dòng `nền-tảng:id`, `#` là ghi chú. Đọc lúc khởi động vào một `HashSet`.
  - **Tự đọc lại**: một task nền kiểm thời gian sửa file mỗi 60 giây, đổi thì đọc lại và thay cả tập (đọc lỗi → giữ tập cũ, báo `warn`). Thêm bài vào danh sách không cần khởi động lại server, không làm đứt lượt tải đang chạy.
  - Quy trình của người vận hành (ghi vào summary): nhận email → xem có hợp lệ → thêm dòng vào file → trong ≤ 60 giây bài bị chặn → trả lời người gửi.
  - `/api/resolve` tra sau khi biết `(platform, id)`, kể cả link rút gọn sau khi mở. Có trong danh sách → `451 CONTENT_REMOVED`; `app.js` có câu báo riêng.
  - Link `/dl` đã phát trước đó tự hết hạn sau ≤ 1 giờ (chấp nhận, ghi vào trang Bản quyền).
- **Log**:
  - `limits.rs` đang ghi `client = <IP>` ở mức `info`. Đổi sang **mã băm có khoá** (sha256 của khoá ngẫu nhiên lúc khởi động + IP, cắt 12 ký tự hex): vẫn nhận ra cùng một người trong một phiên chạy, không lần ngược ra IP, đổi mỗi lần khởi động.
  - Dòng `trace` của M16 cũng băm. Muốn xem IP thật khi debug tunnel thì có cờ riêng, chỉ cho dev.
  - Kiểm lại toàn bộ log để chắc không chỗ nào ghi link hay đường dẫn `/dl/<token>`.
- ✅ Test:
  - 4 trang 200, nội dung có email lấy từ `CONTACT_EMAIL`.
  - Danh sách gỡ: đọc file (dòng trống, ghi chú, dòng sai bị bỏ qua và báo `warn`), tra đúng, `451` + JSON lỗi; sửa file → tập mới có hiệu lực; file hỏng / bị xoá giữa chừng → giữ tập cũ.
  - Đổi `OPERATOR_NAME` → tên trên trang pháp lý đổi theo.
  - Bắt log trong test (`tracing` subscriber riêng) và kiểm không chứa IP / link.
- Nội dung là **bản nháp tốt nhất mình viết được, không phải tư vấn pháp lý**. Việc "nhờ người có chuyên môn đọc lại trước khi chạy công khai" đưa vào tồn đọng (§8).

- *Khi làm (M18):*
  - **Nguồn luật đã đọc** (2026-11-25):
    - Luật 91/2025/QH15: toàn văn đọc trên luatvietnam.vn (trang thương mại, **không phải Công báo**). thuvienphapluat.vn trả 403; PDF trên luatvietnam là bản scan không có chữ.
    - NĐ 356/2025/NĐ-CP: chỉ đọc được nguyên văn **Điều 1–5** (luatvietnam.vn); Điều 6–42 không đọc được; vbpl.moj.gov.vn không phân giải được tên miền.
    - Trang chỉ dẫn luật theo **số hiệu**; nội dung cụ thể dùng: danh sách quyền (Luật 91 Điều 4 khoản 1, viết lại cho dễ đọc) và "phản hồi trong 02 ngày làm việc" (NĐ 356 Điều 5).
  - **Câu hỏi pháp lý để người đọc lại trả lời** (ghi vào §8):
    1. Xử lý IP không xin đồng ý: Luật 91 Điều 11 khoản 1 yêu cầu đồng ý **trước khi thu thập**, trừ các trường hợp Điều 19. Trang hiện chỉ nói rõ IP dùng để làm gì, không nêu căn cứ.
    2. Máy chủ ở nước ngoài (Oracle Cloud, Phase 4): Luật 91 Điều 20 khoản 1 điểm c coi "dùng nền tảng ở ngoài lãnh thổ Việt Nam để xử lý dữ liệu cá nhân thu thập tại Việt Nam" là chuyển dữ liệu ra nước ngoài, kèm hồ sơ đánh giá tác động (Điều 20 khoản 2, 60 ngày). Miễn trừ của Điều 38 khoản 2–3 chỉ áp cho Điều 21, Điều 22 và khoản 2 Điều 33, **không có Điều 20**. Câu hỏi: Điều 20 có áp cho một **cá nhân** chạy trang miễn phí không, và nếu có thì phải làm gì.
    3. "PasteGo" + email có đủ để nêu bên kiểm soát dữ liệu không (§9 dòng 6).
  - Trang Quyền riêng tư nói **đúng** cách IP được dùng (trong bộ nhớ để đếm lượt; log chỉ có mã băm có khoá), không nói "không thu thập IP" (advisor).
  - Đã tìm và sửa 3 chỗ log có thể rò: dòng `trace` M16 (IP thật), `debug` của extractor (`%url`), `detail` của lỗi (stderr yt-dlp có link + id bài). Test bắt log ở mức `TRACE`.
  - `LOG_CLIENT_IP=1` (thay cho "cờ chỉ cho dev"): bản release cũng dùng được vì `phone-tunnel.sh` chạy bản release; server log `warn` khi cờ bật.
  - Trang Liên hệ dùng nút `mailto:`; trang Bản quyền có `?subject=` điền sẵn tiêu đề.
  - Bảng dữ liệu ở trang Quyền riêng tư: dưới 640 px mỗi hàng thành một thẻ (bảng 3 cột phải cuộn ngang, cột cuối bị khuất).
  - Lighthouse 4 trang pháp lý: 100/100/100/100, 28–30 KB.

### M19 — Landing page theo nền tảng
- **Nghiên cứu từ khoá trước khi viết** (đầu M19):
  - Xem gợi ý tìm kiếm của Google và tiêu đề / nội dung các trang đang đứng đầu cho "tải video tiktok", "tải video tiktok không logo", "tải video instagram", "tải reels instagram", "tải video facebook", "tải ảnh tiktok", "tải nhạc tiktok mp3"…
  - Mình **không có số lượt tìm kiếm** (cần Google Keyword Planner, phải có tài khoản Ads). Chốt slug + tiêu đề theo thứ tự xuất hiện của gợi ý và các trang đứng đầu, ghi lý do vào "Khi làm". Sau Phase 4, dữ liệu Search Console sẽ chỉnh lại.
- **Cách viết về chất lượng** (chốt 2026-11-25):
  - "**Không logo**" cho TikTok: ghi thẳng (Phase 0 đã loại format `download` có watermark; bạn đã thử thực tế).
  - Dùng "**chất lượng cao**", **không** hứa "HD" (IG chỉ có một bản, không biết độ phân giải).
  - "Reels", "Story", "ảnh", "nhạc": chỉ ghi loại nội dung đã có trong bộ link mẫu / test.
- Tách ô dán + phần kết quả + `<template>` khỏi `home.html` thành `_tool.html`. Trang chủ và 3 landing page dùng chung, cùng `app.js`, không thêm JS.
- `landing.html`:
  - H1 theo từ khoá, đoạn mở đầu ngắn, **công cụ ngay trên màn hình đầu tiên**.
  - Hướng dẫn lấy link **riêng của app đó**, loại nội dung hỗ trợ / không hỗ trợ (riêng tư, story đã hết hạn…), 3–5 câu hỏi riêng, liên kết sang 2 nền tảng còn lại + FAQ.
  - Không nhồi từ khoá; mỗi trang ≥ 300 từ nội dung có ích.
- Placeholder của ô dán đổi theo nền tảng (ví dụ link TikTok mẫu). Ô dán vẫn nhận **mọi** nền tảng, dán link IG vào trang TikTok vẫn chạy.
- JSON-LD `BreadcrumbList` (Trang chủ › Tải video TikTok); breadcrumb hiện trên trang.
- ✅ Test: trang 200 + meta riêng (E2); Playwright: dán link trên mỗi landing page → kết quả (API giả), 0 vi phạm CSP, giao diện tối đạt tương phản; Lighthouse ≥ 95.

- *Khi làm (M19):*
  - **Từ khoá** (gợi ý Google, `hl=vi&gl=vn`, 2026-11-25): "tải video tiktok" → *miễn phí, ko logo, không có logo hình mờ watermark, hd, sang mp3*; "tải video instagram" → *miễn phí, riêng tư, trên máy tính*, "tải reel instagram về máy", "tải ảnh instagram chất lượng cao"; "tải video facebook" → *1080p 2k 4k, về điện thoại hd, về máy miễn phí*, "tải reels facebook". Các trang đứng đầu "tải video tiktok không logo" là bài hướng dẫn của trang bán điện thoại và công cụ kiểu SnapTik / SSSTik.
  - **Slug giữ như system-design §10**: `/tai-video-tiktok`, `/tai-video-instagram`, `/tai-video-facebook` (khớp đúng cụm từ được gợi ý đầu tiên).
  - **Tiêu đề**: TikTok "Tải video TikTok không logo, chất lượng cao"; Instagram "Tải video, Reels và ảnh Instagram về điện thoại"; Facebook "Tải video Facebook về điện thoại, chất lượng cao".
  - **Không hứa**: "HD/4K" (dùng "chất lượng cao"), "nhạc MP3 của video TikTok" (chỉ bài ảnh có nhạc nền riêng), Story Instagram (chưa thử, thường cần đăng nhập → ghi "thường không lấy được").
  - Trang chủ có khu **"Tải theo nền tảng"** (làm luôn ở M19 thay vì M20, cùng lúc với trang đích); footer có cột "Tải video".
  - Câu hỏi trên landing page là `<details class="qa">` có `id`; FAQ chung (M20) dùng cùng kiểu.
  - Đếm chữ: TikTok 555, Instagram 508, Facebook 452; test giữ ≥ 300 chữ, ≥ 150 chữ không có ở trang chủ, hai trang chung < 80% từ vựng.
  - Lighthouse: `/` và 3 trang đều 100/100/100/100, 30,7–31,8 KB.

### M20 — FAQ + liên kết nội bộ
- `/cau-hoi-thuong-gap`: câu hỏi thật, nhóm theo chủ đề.
  - **Lưu & mở file**: vào Ảnh trên Android / iPhone, chuyển từ app Tệp sang Ảnh, mở ZIP.
  - **Lỗi thường gặp**: riêng tư, không tìm thấy, link hết hạn, quá nhiều lượt.
  - **Chất lượng**: HD ghép là gì, vì sao có bản "có thể không mở được trên máy cũ".
  - **An toàn & quyền riêng tư**: tóm tắt, dẫn sang trang chính sách.
  - **Cài app**: dẫn sang `/huong-dan-cai-dat`.
- Mỗi câu là `<details>` có `id` (chia sẻ được `#…`), mở bằng HTML (không cần JS). **Không** dùng JSON-LD `FAQPage` (Google chỉ còn hiện cho trang chính phủ / y tế từ 2023; thêm vào không có lợi).
- Liên kết nội bộ:
  - Mỗi thông báo lỗi trong `app.js` có liên kết "Xem thêm" tới câu FAQ tương ứng.
  - Trang hướng dẫn cài dẫn sang FAQ và ngược lại; trang chủ có khu "Tải theo nền tảng" dẫn sang 3 landing page.
- ✅ Test: bấm theo mọi link nội bộ trên mọi trang (Playwright), không có link 404; mọi `#id` trỏ tới tồn tại.

- *Khi làm (M20):*
  - FAQ có 5 nhóm, 20 câu, mỗi câu một `id`; mục lục nhóm ở đầu trang. Không dùng JSON-LD `FAQPage`.
  - `app.js`: bảng `FAQ_LINKS` (mã lỗi → `id`), mỗi thông báo lỗi có link "Xem thêm"; lỗi tạm thời (5xx, `UPSTREAM_BLOCKED`, `TIMEOUT`, `BUSY`) cùng dẫn tới `#loi-tam-thoi`. Lỗi "không có mạng" không có link (không mở được trang khác).
  - Trang lỗi phía server (mở link `/dl` hỏng / hết hạn trong trình duyệt) cũng có link tới câu FAQ (`faq_anchor`).
  - `openLinkedAnswer()` trong `app.js` mở `<details>` theo `#id` (Chrome tự làm, trình duyệt khác chưa chắc).
  - Sửa lời hứa "nút chính luôn xem được trên mọi máy" (FAQ + 3 landing page) thành "mở được trên nhiều máy nhất": khi bài không có bản tương thích, nút chính là bản codec mới (`select.rs`).
  - Câu FAQ về nhãn "HD" chỉ giải thích nhãn (nền tảng gọi là HD mà không cho con số), không hứa chất lượng (advisor).
  - Khu "Tải theo nền tảng" trên trang chủ đã làm ở M19.
  - Lighthouse `/cau-hoi-thuong-gap` 100/100/100/100 (31,5 KB).

### M21 — Kiểm tra tổng + tóm tắt
- Lighthouse mọi trang index được (trung vị 3 lần), chế độ sáng + tối.
- Test tổng hợp E2 trên toàn bộ danh sách trang; xem lại tiêu đề / mô tả không trùng nhau.
- Thử nhanh bằng Claude in Chrome: mọi trang, console sạch, giao diện tối.
- **Kiểm tra trước khi lên mạng** cho Phase 4, ghi vào summary:
  - Đặt `PUBLIC_BASE_URL=https://pastego.site`.
  - Chuyển `www` → tên miền gốc.
  - Gửi sitemap trong Search Console.
  - Kiểm ảnh OG bằng công cụ xem trước khi chia sẻ.
  - Chạy Rich Results Test trên URL thật.
- `docs/phases/phase-3-summary.md`, cập nhật system-design (§10 slug đã chốt, §12, §13 log, §15 biến mới, §16), PLAN.md.

- *Khi làm (M21):*
  - `lighthouse.sh` có `DARK=1` (`--force-dark-mode`); đo 10 trang trong sitemap ở cả hai chế độ.
  - Thử thật danh sách gỡ với yt-dlp thật: `takedown-key.sh` → thêm dòng khi server đang chạy → `451` sau 49 giây; log sạch.
  - Claude in Chrome: 10 trang 200 + `ETag` + một `<h1>` + canonical đúng; dán link TikTok thật trên `/tai-video-tiktok` (chế độ tối) → kết quả + thumbnail thật, 0 vi phạm CSP, console sạch.
  - Checklist trước khi lên mạng và tồn đọng pháp lý: [phase-3-summary.md](phase-3-summary.md) §6–§7.

## 5. Chiến lược test

### 5.1 Rust (`cargo test`, không cần mạng)
- **Theo danh sách trang**: một test chạy qua mọi trang trong `site.rs`.
  - Kiểm: status 200, `<title>` / description (độ dài, không trùng), một `<h1>`, canonical, OG, JSON-LD parse được bằng `serde_json`.
  - Kiểm thêm: `noindex` đúng chỗ, CSP hash vẫn khớp.
- **Sitemap / robots**: nội dung chính xác; sitemap là XML hợp lệ, chỉ có trang `indexable`.
- **Config**: `PUBLIC_BASE_URL` hợp lệ / không hợp lệ.
- **Danh sách gỡ**: đọc file, tra cứu, `451`; link rút gọn tra sau khi mở.
- **Log**: subscriber thu log trong test, kiểm không có IP thô, link, token.

### 5.2 Giao diện — Playwright (`tests/ui/`)
- `pages.spec.js`, chạy trên cả `android`, `iphone` và `desktop`:
  - Mọi trang mới: 0 vi phạm CSP, có nút sáng / tối.
  - Landing page: dán link → kết quả (API giả).
  - Lỗi `CONTENT_REMOVED` có câu báo riêng.
  - Bấm theo mọi link nội bộ: 200.

### 5.3 Lighthouse
`scripts/lighthouse.sh` với danh sách trang đọc từ sitemap (không phải tự gõ).

### 5.4 Thử tay
Claude in Chrome trên server local. Trên S24 qua `scripts/phone-tunnel.sh` thì **tuỳ chọn**: Phase 3 chủ yếu là nội dung, giao diện dùng lại thành phần đã thử ở Phase 2.

## 6. Ghi chú học (D16)

Mỗi milestone 1 bài trong **`docs/learn-rust/phase-3/`**.

- **Rust dự kiến**:
  - Extractor `State` trong page handler, `Arc<Config>`.
  - Mảng `const` của struct (`&'static str`), askama `include` / `macro` để dùng lại khối HTML.
  - Kiểm và chuẩn hoá URL bằng crate `url`, dựng văn bản có escape (XML).
  - `HashSet` + đọc file lúc khởi động, thêm mã lỗi mới (`451`).
  - Hash có khoá cho log, subscriber `tracing` trong test.
- **Kiến thức web**:
  - Canonical, cách Google đọc `robots.txt` (chặn thu thập ≠ chặn index), sitemap.
  - Open Graph, JSON-LD / schema.org và vì sao không trông vào rich result.
  - Nội dung "có ích" theo hướng dẫn của Google, liên kết nội bộ.
  - Cơ bản về dữ liệu cá nhân trên web (cookie, `localStorage`, bên thứ ba thấy IP qua ảnh nhúng).

## 7. Rủi ro trong Phase 3

| Rủi ro | Giảm thiểu |
|---|---|
| Nội dung pháp lý sai so với luật / sai so với cách hệ thống chạy | Viết từ code (bảng đối chiếu E5); đọc văn bản luật gốc khi viết; **người có chuyên môn đọc lại** trước khi chạy công khai (§8) |
| Hứa điều chưa đúng trên landing page ("không logo", "HD") → người dùng thất vọng, mất uy tín | Chỉ viết điều đã kiểm bằng file thật (M19) |
| Landing page bị Google coi là nội dung mỏng / trùng lặp (3 trang na ná nhau) | Mỗi trang có hướng dẫn + câu hỏi **riêng** của nền tảng; không sinh tự động từ một mẫu chữ |
| Dùng tên nền tảng trong tiêu đề → khiếu nại nhãn hiệu | Chỉ dùng để **mô tả** (tải video từ TikTok), không dùng logo / màu của họ; tuyên bố không liên kết mọi trang |
| Quên đặt `PUBLIC_BASE_URL` khi deploy → canonical trỏ về `localhost` | `warn` lúc khởi động bản release; mục kiểm tra trước khi lên mạng (M21) |
| `contact@pastego.site` chưa nhận được thư → yêu cầu gỡ bị lạc | Bạn bật chuyển tiếp email và gửi thử (§8) trước khi chạy công khai |
| Thêm nội dung làm nặng trang, tụt Lighthouse | Không ảnh, không JS mới; FAQ dùng `<details>`; đo mọi trang ở M21 |

## 8. Việc ngoài code (bạn làm)

- **Tên miền `pastego.site`**: nếu chưa mua thì mua. Chưa cần trỏ DNS về server (Phase 4).
- **Email `contact@pastego.site`**: bật chuyển tiếp về hộp thư của bạn, ví dụ Cloudflare Email Routing (miễn phí) hoặc chuyển tiếp của nhà đăng ký tên miền, rồi gửi thử một thư. Cần xong **trước khi chạy công khai** (Phase 4).
- *(Tuỳ chọn, làm sớm được)* Google Search Console: thêm property dạng **Domain** và xác minh bằng bản ghi DNS TXT. Không cần server chạy; Phase 4 chỉ việc gửi sitemap.
- **Trước khi chạy công khai**: nhờ người có chuyên môn pháp lý đọc 3 trang Điều khoản / Quyền riêng tư / Bản quyền. Hỏi kèm: *"chỉ ghi PasteGo + email làm bên vận hành có đủ không?"* Chưa đủ thì đổi `OPERATOR_NAME` sang tên bạn (hoặc "PasteGo do … vận hành"). Kèm 2 câu hỏi ở "Khi làm (M18)": căn cứ xử lý IP không xin đồng ý, và máy chủ ở nước ngoài có phải lập hồ sơ chuyển dữ liệu ra nước ngoài không.

## 9. Quyết định đã chốt (2026-11-25)

| # | Câu hỏi | Chốt |
|---|---|---|
| 1 | Tên miền | **pastego.site**; canonical dùng tên miền gốc (không `www`) |
| 2 | Email liên hệ / DMCA | **contact@pastego.site** (thay Gmail trong D9, `Config` mặc định, `.env.example`) |
| 3 | "Index + Search Console + CWV" | Chuyển sang **cuối Phase 4**; Phase 3 xong khi sẵn sàng index và đo được ở máy local |
| 4 | Nội dung pháp lý | Mình viết bản nháp sát với hệ thống, có căn cứ luật Việt Nam; **không phải tư vấn pháp lý**, cần người có chuyên môn đọc lại (tồn đọng) |
| 5 | Đánh số milestone | M17–M21, tiếp nối Phase 2 |
| 6 | Bên vận hành trên trang pháp lý | **"PasteGo" + email**, đặt qua `OPERATOR_NAME`; người đọc lại về pháp lý xác nhận, đổi sang tên thật bất cứ lúc nào (sửa một biến). "PasteGo" chưa phải pháp nhân nên trách nhiệm thực tế vẫn là người vận hành |
| 7 | Takedown | Gỡ theo **từng bài**; phản hồi **trong 5 ngày làm việc**; server **tự đọc lại** danh sách mỗi 60 giây. Chặn cả tài khoản → tồn đọng |
| 8 | Log | Giữ tối đa **7 ngày** (ghi trên trang Quyền riêng tư; Phase 4 cấu hình xoay vòng) |
| 9 | Cache trang | Dựng sẵn lúc khởi động + `ETag`/`304` (M17); CDN cache HTML ở Phase 4; không dùng service worker trả trang cũ |
| 10 | Chữ trên landing page | "Không logo" (TikTok) ghi thẳng; dùng "chất lượng cao", không hứa "HD" |
