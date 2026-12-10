# Phase 3 — Trang pháp lý + nền tảng SEO · Tóm tắt

> Trạng thái: **xong ở máy local (M17–M21, 2026-11-25)**. Chạy liền các bước theo yêu cầu của bạn, không dừng giữa milestone. Còn lại (ngoài code): người có chuyên môn đọc lại trang pháp lý (§7). Email `contact@pastego.site` đã nhận được thư (2026-11-30). · Plan: [phase-3-plan.md](phase-3-plan.md) (quyết định lúc làm ở mục *"Khi làm"* của từng milestone) · Ghi chú học: [learn-rust/phase-3/](../learn-rust/README.md)

## 1. Mục tiêu

Trang có đủ nền tảng để lên Google:
- mỗi trang có tiêu đề, mô tả, canonical, ảnh chia sẻ;
- có `sitemap.xml` và `robots.txt`;
- có trang riêng cho từng nền tảng và trang FAQ;
- có đủ trang pháp lý để chạy công khai, và mỗi lời hứa trên đó đều có code đứng sau.

Việc được Google index thật chuyển sang cuối Phase 4.

## 2. Kết quả theo điều kiện hoàn thành

| # | Điều kiện | Kết quả |
|---|---|---|
| E1 | Đủ trang, không trang mồ côi | ✅ 10 trang index được: trang chủ, 3 landing page, hướng dẫn cài, FAQ và 4 trang pháp lý. Footer (mọi trang) dẫn tới tất cả. Playwright bấm mọi link nội bộ của mọi trang trong sitemap: đều 200, mọi `#id` có thật. Test `every_hand_written_route_is_known` bắt route viết tay không có trong danh sách trang |
| E2 | `<title>` ≤ 60, description 70–160, một `<h1>`, canonical, OG, JSON-LD | ✅ Test Rust chạy qua **mọi** trang của `site::PAGES`: đếm theo ký tự (không theo byte), không trùng nhau, JSON-LD parse được, breadcrumb khớp tên trang. Trang `noindex` không có canonical / OG / JSON-LD |
| E3 | `robots.txt`, `sitemap.xml` | ✅ So khớp nguyên văn `robots.txt`. Sitemap đúng tập trang index được, `<lastmod>` lấy từ danh sách trang, không có `/share` hay `/offline` |
| E4 | Lighthouse mobile ≥ 95 mọi trang, ≤ 60 KB | ✅ Xem §2.1: cả 10 trang, sáng và tối, Accessibility / Best Practices / SEO đều **100**, Performance **98–100**. Trang có công cụ dán link 31,4–32,5 KB |
| E5 | Nội dung pháp lý khớp hệ thống | ✅ Bảng đối chiếu ở §2.2. Test `the_privacy_page_matches_the_code` và `the_copyright_page_promises_what_the_takedown_list_does` gắn từng con số trên trang với hằng số trong code. Test log ở mức `TRACE`: không IP, không link, không id bài, không token |
| E6 | Danh sách gỡ → `451` | ✅ Test Rust (kể cả bài đang trong cache, file bị xoá hoặc hỏng giữa chừng) và Playwright (câu báo riêng, không có nút "Thử lại"). **Thử thật**: server với yt-dlp thật, link TikTok thật. `takedown-key.sh` in `tiktok:7658861391901740308`; thêm dòng đó vào file khi server đang chạy thì 49 giây sau bài bị chặn (`451`). Log không có link, id bài hay IP |
| E7 | fmt, clippy, test, `node --check`, Playwright, CSP | ✅ `cargo fmt --check`, `clippy -D warnings`, **225** test Rust (8 test mạng thật `#[ignore]`), `node --check` mọi file JS, Playwright **125 qua, 1 bỏ qua** (`android` + `iphone` + `desktop`). 0 vi phạm CSP trên mọi trang trong sitemap, sáng và tối (Playwright). Claude in Chrome: 10 trang trả 200 + `ETag` + canonical đúng; dán link TikTok thật trên `/tai-video-tiktok` (chế độ tối) → kết quả + thumbnail thật, 0 vi phạm CSP, console sạch |
| E8 | Tài liệu tóm tắt | ✅ File này |

### 2.1 Lighthouse (mobile, trung vị 3 lần, Lighthouse 13.6.0)

Điểm theo thứ tự Performance / Accessibility / Best Practices / SEO. Chế độ tối đo bằng `DARK=1` (`--force-dark-mode`; đã chụp màn hình kiểm là trang hiện giao diện tối).

| Trang | Sáng | Tối | Truyền tải | CLS |
|---|---|---|---|---|
| `/` | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 | 31,4 KB | 0 |
| `/tai-video-tiktok` | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 | 32,5 KB | 0 |
| `/tai-video-instagram` | 100 / 100 / 100 / 100 | 98 / 100 / 100 / 100 | 32,3 KB | 0 |
| `/tai-video-facebook` | 99 / 100 / 100 / 100 | 100 / 100 / 100 / 100 | 32,2 KB | 0 |
| `/huong-dan-cai-dat` | 100 / 100 / 100 / 100 | 99 / 100 / 100 / 100 | 30,7 KB | 0,030 |
| `/cau-hoi-thuong-gap` | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 | 31,6 KB* | 0 |
| `/dieu-khoan-su-dung` | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 | 29,9 KB | 0 |
| `/chinh-sach-quyen-rieng-tu` | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 | 31,2 KB | 0 |
| `/ban-quyen` | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 | 29,8 KB* | 0 |
| `/lien-he` | 100 / 100 / 100 / 100 | 100 / 100 / 100 / 100 | 29,0 KB | 0 |

\* Lượt đo chung (máy đang bận, chạy cùng server thử thật) báo 20,8 KB và 19,0 KB, thấp bất thường. Đo lại riêng hai trang này: 31,6 KB và 29,8 KB (ghi trong bảng). Điểm 98–99 là Performance dao động giữa các lần đo (Total Blocking Time), vẫn trên ngưỡng 95.

### 2.2 Đối chiếu trang pháp lý với code (E5)

| Lời hứa trên trang | Code / test giữ lời hứa |
|---|---|
| Không cookie | Không chỗ nào đặt `Set-Cookie`; test đọc `app.js` / `save.js` / `install.js`: không có `document.cookie` |
| `localStorage` chỉ có `pg-theme` | `static/theme.js` (`var KEY = 'pg-theme'`); test: các script khác không dùng `localStorage` |
| Không lưu file | `src/stream/` chuyển tiếp từng đoạn (`direct`, `mux` qua pipe, `zip` stream); yt-dlp `--no-cache-dir` |
| Kết quả phân tích ≤ 10 phút, link rút gọn ≤ 24 giờ, trong bộ nhớ | `cache::CACHE_TTL`, `cache::SHORT_LINK_TTL` (test so với chữ trên trang) |
| Link tải hết hạn sau 60 phút, máy chủ không giữ | `token::TOKEN_TTL`; token tự chứa, mã hoá (ADR-2) |
| IP chỉ trong bộ nhớ để đếm lượt; log chỉ có mã băm đổi mỗi lần khởi động | `limits::LogTag` (khoá ngẫu nhiên lúc khởi động); `tests/log_privacy_test.rs` |
| Link không vào log; lỗi công cụ được xoá link và id bài | `error::log_safe`; dòng `debug` của extractor không còn `%url`; test log |
| Log giữ tối đa 7 ngày | **Phase 4** (xoay vòng log của Docker / journald), ghi trong checklist §6 |
| Ảnh xem trước tải từ CDN của TikTok / Meta, có tắt Referer | CSP `img-src` (ADR-9), `Referrer-Policy: no-referrer`, `referrerpolicy` trên `<img>` |
| File tải đi qua máy chủ (nền tảng thấy IP máy chủ) | `/dl`, `/zip` stream qua server (ADR-3) |
| Giới hạn ở trang Điều khoản | Lấy từ `Config` lúc dựng trang (test đổi cấu hình → chữ đổi theo) |
| Bài bị chặn "trong vòng 1 phút", với mọi cách viết link | `takedown::RELOAD_EVERY = 60 s`; tra theo `info.id` sau khi phân tích |
| Email, tên bên vận hành | `CONTACT_EMAIL`, `OPERATOR_NAME` (test) |
| Phản hồi yêu cầu quyền riêng tư trong 02 ngày làm việc; yêu cầu gỡ trong 5 ngày làm việc | Việc của người vận hành (bạn), không phải code |

## 3. Đã làm

| Milestone | Commit | Nội dung |
|---|---|---|
| (plan) | `e6a7176` | Chốt tên vận hành, takedown, thời gian giữ log, cache trang, cách viết |
| M17 | `036b561` | `site.rs` (danh sách trang), `PUBLIC_BASE_URL` được kiểm, `OPERATOR_NAME`, `page_cache.rs` (dựng sẵn + `ETag`/`304`), canonical / OG / JSON-LD / breadcrumb, `robots.txt` + `sitemap.xml`, footer + dòng không liên kết, ảnh OG, `lighthouse.sh` đọc sitemap |
| M18 | `67cfba0` | 4 trang pháp lý, danh sách gỡ (`451`, tự đọc lại, `takedown-key.sh`), mã băm có khoá cho IP, `log_safe`, test log, bảng thành thẻ trên điện thoại |
| M19 | `3df1dba` | `_tool.html` + `Tool`, `landing.html` + 3 landing page, khu "Tải theo nền tảng" trên trang chủ, cột footer "Tải video" |
| M20 | `350eef6` | FAQ (20 câu, 5 nhóm), "Xem thêm" dưới mọi lỗi (`FAQ_LINKS`), trang lỗi `/dl` có link FAQ, mở câu trả lời theo `#id` |
| M21 | (commit này) | Lighthouse sáng + tối mọi trang (`DARK=1`), thử thật danh sách gỡ, Claude in Chrome, system-design v0.5, tóm tắt |

## 4. Phát hiện / bài học

- **Test xanh ngay lần đầu chưa chứng minh gì.** Test log lúc đầu xanh, nên mình thêm một kiểm tra rằng dòng lỗi đã làm sạch (`[TikTok] <id>:`) **có** trong log: test thật sự đọc được log, không phải log rỗng. Cùng ý đó: test đọc `FAQ_LINKS` trong `app.js` đòi ít nhất 8 mục, để nếu cách viết bảng đổi thì test đỏ chứ không xanh oan.
- **Ba chỗ rò dữ liệu trong log** mà chỉ test ở mức `TRACE` mới bắt được: dòng `trace` của M16 (IP thật), `debug` của extractor (`%url`), `detail` của lỗi (stderr yt-dlp có link và id bài).
- **Làm sạch quá tay cũng hỏng**: lần đầu `log_safe` biến `[error] HttpError:` của gallery-dl thành `[error] <id>:`, mất luôn tên lỗi. Đã bỏ qua các nhãn mức log.
- **Câu chữ phải theo code, kể cả khi viết thấy hợp lý**: "nút chính luôn xem được trên mọi máy" sai khi bài chỉ có bản codec mới (`select.rs` lấy bản `modern` làm nút chính). Đã sửa thành "mở được trên nhiều máy nhất".
- Nhạc MP3 của TikTok chỉ có ở **bài ảnh**, không có ở video. Gợi ý tìm kiếm có "tải video tiktok sang mp3", nhưng trang không hứa điều đó.
- `display: flex` trên `<summary>` làm mất dấu tam giác: người dùng không biết là bấm được. Đã thêm `+/−`.
- Bảng 3 cột trên điện thoại phải cuộn ngang, cột cuối bị khuất. Đổi thành thẻ dưới 640 px.
- Nguồn luật: thuvienphapluat.vn chặn tải tự động (403), PDF luật trên luatvietnam là bản scan, vbpl.moj.gov.vn không phân giải được tên miền. Toàn văn Luật 91 đọc được trên luatvietnam.vn; Nghị định 356 chỉ đọc được Điều 1–5.

## 5. Quyết định mới hoặc thay đổi

Chi tiết ở *"Khi làm"* của từng milestone; ADR mới là ADR-18 đến ADR-20 trong system-design. Tóm tắt:

- Route của trang dựng **từ danh sách trang**; trang `noindex` không có canonical / OG.
- Trang tĩnh dựng một lần lúc khởi động + `ETag` yếu (ADR-18).
- Danh sách gỡ theo id của extractor, đọc lại mỗi 60 giây (ADR-19); IP trong log là mã băm có khoá (ADR-20).
- `LOG_CLIENT_IP=1` thay cho "cờ chỉ cho bản dev", vì `phone-tunnel.sh` chạy bản release.
- Khu "Tải theo nền tảng" trên trang chủ làm ở M19 (plan để M20).
- Slug giữ như system-design §10; tiêu đề theo gợi ý tìm kiếm (M19).
- Không dùng chữ "HD/4K", không hứa MP3 cho video TikTok hay Story Instagram.

## 6. Kiểm tra trước khi lên mạng (cho Phase 4)

> *Rà lại 2026-12-10 theo D29 / D36 (Render, không lên công khai). `[~]` = bỏ, không còn áp dụng.*

- [x] `PUBLIC_BASE_URL=https://pastego.site` (đặt trên Render) (server từ chối giá trị sai; bản release còn trỏ `localhost` thì log `warn`).
- [~] *Render tự lo `www` + HTTPS.* `www.pastego.site` → chuyển hẳn (301) về `https://pastego.site`; HTTP → HTTPS.
- [~] *Không có Caddy.* **Tắt log truy cập của Caddy**: nó sẽ ghi IP thật và `/dl/<token>`, trái với trang Quyền riêng tư.
- [x] *Render (workspace Hobby) tự xoá log sau 7 ngày, đúng lời hứa.* Xoay vòng log của container: **giữ tối đa 7 ngày** (đúng như trang Quyền riêng tư).
- [x] Không đặt `LOG_CLIENT_IP` trên server (`render.yaml` không có).
- [~] *Render free không có volume, chưa dùng.* `TAKEDOWN_FILE` trỏ tới một file trên volume (giữ qua các lần deploy); ghi quy trình gỡ vào sổ vận hành: nhận email → kiểm → `scripts/takedown-key.sh <link>` → thêm dòng → trả lời.
- [x] *Render có Cloudflare đứng trước: trang Quyền riêng tư sửa ở D37; `TRUSTED_PROXIES` không đặt (rate limit coi mọi người chung một IP, đủ cho dùng cá nhân).* Nếu đặt Cloudflare (CDN / proxy) trước server: **cập nhật trang Quyền riêng tư** (Cloudflare thấy IP người dùng), đặt `TRUSTED_PROXIES` đúng, và cache HTML theo `ETag`.
- [x] Email `contact@pastego.site` nhận được thư (gửi thử, 2026-11-30).
- [~] *Không lên công khai.* Gửi `https://pastego.site/sitemap.xml` trong Google Search Console.
- [~] *Trang khoá, ảnh xem trước không mở được.* Kiểm ảnh xem trước khi chia sẻ link (Facebook Sharing Debugger, gửi thử qua Zalo / Messenger).
- [~] *Không lên công khai.* Rich Results Test trên URL thật: `WebApplication` sẽ bị báo **thiếu `aggregateRating` / `review`**. Đó là cảnh báo, chấp nhận; **không** thêm đánh giá bịa.
- [~] *Không bật.* Analytics (nếu bật): cập nhật trang Quyền riêng tư **trước**, cùng commit.

## 7. Tồn đọng

- **Người có chuyên môn pháp lý đọc lại** Điều khoản / Quyền riêng tư / Bản quyền trước khi chạy công khai, kèm 3 câu hỏi:
  1. Căn cứ xử lý IP mà không xin đồng ý (Luật 91 Điều 11 khoản 1 yêu cầu đồng ý trước khi thu thập, trừ các trường hợp ở Điều 19). Trang hiện chỉ nói IP dùng để làm gì.
  2. Máy chủ ở nước ngoài (Oracle Cloud): Luật 91 Điều 20 khoản 1 điểm c coi "dùng nền tảng ở ngoài lãnh thổ Việt Nam để xử lý dữ liệu cá nhân thu thập tại Việt Nam" là chuyển dữ liệu ra nước ngoài, kèm hồ sơ đánh giá tác động trong 60 ngày (Điều 20 khoản 2). Miễn trừ ở Điều 38 khoản 2–3 (doanh nghiệp nhỏ, khởi nghiệp, hộ kinh doanh, siêu nhỏ) chỉ áp cho **Điều 21, Điều 22 và khoản 2 Điều 33**, không có Điều 20. Câu hỏi: Điều 20 có áp cho một **cá nhân** chạy trang miễn phí, chỉ xử lý IP trong bộ nhớ, không, và nếu có thì phải làm gì (hay nên đặt máy chủ ở Việt Nam).
  3. Chỉ ghi "PasteGo" + email làm bên kiểm soát dữ liệu có đủ không. Chưa đủ thì đổi `OPERATOR_NAME`.
- Đối chiếu trích dẫn luật với **Công báo** (đã đọc qua luatvietnam.vn; Nghị định 356 mới đọc được Điều 1–5).
- Chặn **cả tài khoản** trong danh sách gỡ (hiện theo từng bài).
- Sau Phase 4: dùng dữ liệu Search Console để chỉnh tiêu đề / mô tả các landing page.
- Thử tay trên iPhone thật (từ Phase 2).

## 8. Sẵn sàng cho Phase 4

- Mọi trang có canonical / sitemap đúng **khi** đặt `PUBLIC_BASE_URL`, không phải sửa code.
- Trang tĩnh có `ETag`, nên CDN cache và hỏi lại được.
- Phần pháp lý và log đã khớp nhau. Phase 4 chỉ còn làm cho cấu hình server giữ đúng lời hứa (log 7 ngày, Caddy không log truy cập).
