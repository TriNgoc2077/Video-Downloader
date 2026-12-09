# Học Rust qua PasteGo

Mỗi milestone có một bài ghi chú, giải thích **các khái niệm Rust xuất hiện lần đầu** trong code của milestone đó — bằng ví dụ lấy từ chính dự án. Từ Phase 2 có thêm mục ngắn **"Kiến thức web"** cho các khái niệm web quan trọng (CSP, service worker, Web Share…), không giải thích JS/HTML cơ bản.

Bài ghi chú nằm theo thư mục của từng phase: `phase-1/`, `phase-2/`, … Số milestone đánh tiếp nối qua các phase (Phase 1: M1–M9, Phase 2: M10–M16, Phase 3: M17–M21, Phase 4: M22–M28, Phase 5: từ M29).

## Phase 1 — Backend lõi ([`phase-1/`](phase-1/))

| Bài | Milestone | Khái niệm chính |
|---|---|---|
| [M1 — Khung dự án](phase-1/m1-khung-du-an.md) | M1 | Cargo, module, `struct`/`enum`, `Option`/`Result`/`?`, `match`, ownership cơ bản, trait, generic, closure, `Arc`, async/await, macro, test |
| [M2 — Nhận diện & chuẩn hoá URL](phase-1/m2-nhan-dien-url.md) | M2 | `String` vs `&str`, `const`/tuple/slice, iterator, `match` trên slice, trường riêng tư, `mut`/`&mut`, trait tự định nghĩa + bản giả, builder, `Mutex`, wiremock, `#[ignore]` |
| [M3 — Extractor](phase-1/m3-extractor.md) | M3 | module thư mục, `pub(crate)`, enum mang dữ liệu, serde `Deserialize`/`Value`, chạy tiến trình con, `Drop`, `Semaphore`, `timeout`, `try_join!`, struct generic + `where`, chuỗi `From` cho lỗi, lifetime `'a`, sắp xếp nhiều tiêu chí, let-chain/`let else`, `AtomicUsize` |
| [M4 — Token & tên file](phase-1/m4-token.md) | M4 | mã hoá có xác thực (AEAD), tự cài `FromStr`, tự viết `Debug` để giấu bí mật, struct mượn/sở hữu cho serde, thao tác byte (`split_first`, `split_at`, XOR), UTF-8 byte vs ký tự, `matches!` với khoảng ký tự, `const fn`, khi nào dùng `expect`, đưa thời gian vào làm tham số, `#[allow]` có lý do |
| [M5 — API resolve + cache](phase-1/m5-api-resolve.md) | M5 | trait object `dyn`, `Pin<Box<dyn Future>>`/`Box::pin`, blanket impl, ép kiểu `Arc<T>` → `Arc<dyn Trait>`, `pub type`, extractor của axum (`State`, `Json`, `JsonRejection`), destructuring trong tham số, `skip_serializing_if`, cache single-flight (moka), tuple, `bool::then`, log có cấu trúc, test `spawn`/`abort`/`timeout` |
| [M6 — Tải file & ghép HD](phase-1/m6-download.md) | M6 | `Stream` (iterator bất đồng bộ), `unfold`, body stream + cắt kết nối khi lỗi, `'static`/`Send` cho body, `acquire_owned`, header HTTP (`HeaderName`/`HeaderValue`), closure `move`, `tokio::spawn` + `JoinHandle`, shadowing, `let … else` với enum, `OnceLock`, test với CDN giả |
| [M7 — ZIP "Tải tất cả"](phase-1/m7-zip.md) | M7 | định dạng nhị phân (little-endian `to_le_bytes`, cờ bit `<<`/`\|`, `as` cắt số), struct làm sổ ghi chép, `Option::take`, `finish(self)` tiêu thụ giá trị, `mem::replace`, `BoxStream`/`.boxed()`, `Vec` làm ngăn xếp, `div_euclid`/`clamp`, CRC32, khối deflate "không nén", test bằng nhiều trình đọc độc lập (kể cả đọc tuần tự) |
| [M8 — Giới hạn & chống lạm dụng](phase-1/m8-limits.md) | M8 | middleware axum (`from_fn_with_state`, `Next`, thứ tự `.layer`/`route_layer`, `merge`), request extensions + newtype, tự cài `Drop` (RAII), `HashMap::entry`, phép bit trên `u128`, `to_canonical`, `NonZeroU32`, hàm generic với nhiều trait bound, thuật toán rate limit |
| [M9 — Kiểm thử thật & đo đạc](phase-1/m9-kiem-thu-that.md) | M9 | task nền (`tokio::spawn` + `interval`), biến atomic (`AtomicU8`, `Ordering`), enum ↔ số (`as u8`), `Arc<[T]>`, closure làm "nhà máy", `matches!` có điều kiện, response dạng tuple, `BTreeMap`, struct update `..Default`, bản `release` và `debug`, đo RAM qua `/proc`, `strace` |

## Phase 2 — Giao diện + PWA ([`phase-2/`](phase-2/))

Viết dần theo [plan Phase 2](../phases/phase-2-plan.md). Mỗi bài có thêm mục **"Kiến thức web"** (chỉ các khái niệm quan trọng).

| Bài | Milestone | Khái niệm chính |
|---|---|---|
| [M10 — Khung trang SSR & tài nguyên tĩnh](phase-2/m10-khung-trang.md) | M10 | askama (`#[derive(Template)]`, `extends`/`block`, escape, `\|safe`), `include_str!`/`include_bytes!`, `LazyLock`, sha2 + hex, router con có lớp riêng, extractor `Uri`, `is_some_and`, `&impl Trait` · Web: CSP hash, cấm `style=""`, tên file có hash + `immutable`, không nén `/dl` |
| [M11 — Dán nguyên tin nhắn](phase-2/m11-dan-tin-nhan.md) | M11 | `split` với closure, `find_map`, `.ok()`, `impl Iterator`, `is_char_boundary`, let-else, đổi chữ ký hàm để giữ giá trị · Web: `<template>` + `textContent`, khối JSON chữ giao diện, `AbortController`, `Retry-After`, Playwright với API giả |
| [M12 — Kết quả & tải từng file](phase-2/m12-ket-qua.md) | M12 | response extensions (type map, turbofish `get::<T>()`), `from_fn` middleware không state, thứ tự đọc request trước `next.run`, `match` trả tuple, `let Some(&x)` · Web: `Sec-Fetch-Mode` + content negotiation, `Content-Disposition` vs thuộc tính `download`, làm mới link trước hạn, `referrerpolicy`, `aspect-ratio` chống CLS |
| [M13 — Lưu vào Ảnh & Tải tất cả](phase-2/m13-luu-vao-anh.md) | M13 | `serde_json::json!`, JSON an toàn trong `<script>` (`<`), `new()` + `impl Default` · Web: Web Share với file, user activation (2 lần bấm), `ReadableStream` + tiến độ, xử lý `410`/`429` giữa chừng, `import()` động, `<dialog>` |
| [M14 — PWA](phase-2/m14-pwa.md) | M14 | tạo file lúc khởi động (`LazyLock` + `json!` + `replace`), auto-deref trong closure, `RawQuery` + `form_urlencoded`, `Cow<str>`, `flatten` trên `Option`, `if let` trong askama + `{%- -%}` · Web: manifest + icon maskable/apple-touch, vòng đời service worker, vì sao không chặn `/dl`, Share Target |
| [M15 — Trang hướng dẫn cài đặt](phase-2/m15-huong-dan-cai-dat.md) | M15 | thêm trang = struct + handler + route, `{% block scripts %}` · Web: Lighthouse (trung vị, đọc kết quả, những gì nó không đo), CLS, vùng chạm 48 px, `<details>` không cần JS, `beforeinstallprompt`, `display-mode: standalone` |
| [M16 — Thử trên điện thoại thật](phase-2/m16-thu-tren-dien-thoai.md) | M16 | `tracing::trace!` có trường (`%`), `RUST_LOG` theo module, bash `trap` + `wait` · Web: secure context, tunnel HTTPS, IP client qua proxy tin cậy, cố định `TOKEN_KEY` khi thử |
| [M16b — Giao diện sáng / tối](phase-2/m16b-giao-dien-sang-toi.md) | M16b | Hàm riêng tư dùng chung (`csp_hash`), CSP hash cho script inline · Web: tránh nháy giao diện, `data-theme` + `prefers-color-scheme`, `color-scheme`, `aria-pressed`, giới hạn `page.route` khi có service worker trên WebKit |

## Phase 3 — Trang pháp lý + nền tảng SEO ([`phase-3/`](phase-3/))

Viết dần theo [plan Phase 3](../phases/phase-3-plan.md).

| Bài | Milestone | Khái niệm chính |
|---|---|---|
| [M17 — Nền SEO chung](phase-3/m17-nen-seo.md) | M17 | `const` mảng struct `&'static str`, router dựng bằng `fold`, `LazyLock` cho footer, suy kiểu của `collect`, `panic!` lúc khởi động, `Bytes` (đếm tham chiếu), `get_all` + `flat_map` + `any`, crate `url`, `is_none_or`, `cfg!(debug_assertions)`, test đọc mã nguồn bằng `include_str!` · Web: canonical, `robots.txt` ≠ `noindex`, sitemap, Open Graph, JSON-LD, `ETag` yếu + `304` |
| [M18 — Trang pháp lý, danh sách gỡ, log không có IP](phase-3/m18-phap-ly-go-noi-dung.md) | M18 | `RwLock` vs `Mutex`, `HashSet` của tuple (cần `Hash`), thay cả khối bằng `Arc`, `fs::metadata`, `spawn_blocking`, `self: &Arc<Self>`, mã băm có khoá, `MakeWriter` + kiểu liên kết, `set_default` + guard, struct có lifetime trong askama · Web: `451`, dữ liệu trên máy người dùng (cookie / `localStorage` / cache SW), ảnh nhúng bên thứ ba thấy IP, bảng thành thẻ trên điện thoại |
| [M19 — Landing page theo nền tảng](phase-3/m19-landing-page.md) | M19 | askama `include` (dùng chung biến), `extends` hai tầng + block mở mới, gom trường vào struct, struct update `..Self::new()`, viết tắt tên trường, mượn `&mut` một trường, `replace_range` · Web: nghiên cứu từ khoá bằng gợi ý tìm kiếm, hứa đúng điều đã kiểm, nội dung mỏng / trùng lặp |
| [M20 — FAQ và liên kết nội bộ](phase-3/m20-faq.md) | M20 | `match` nhiều mẫu `A \| B`, `Option::map` + `format!` (đối số vị trí + biến trong chuỗi), test chéo Rust ↔ JS bằng `include_str!` + slice theo byte · Web: `<details id>` chia sẻ được, mở theo `#…` + `hashchange`, dấu `+/−` khi `summary` là flex, không dùng `FAQPage`, liên kết nội bộ / trang mồ côi |
| [M21 — Kiểm tra tổng](phase-3/m21-kiem-tra-tong.md) | M21 | (không Rust mới) ba lớp kiểm, bash `${VAR:+…}`, `curl -w '%{http_code}'`, chờ điều kiện thay vì `sleep` mù, bỏ mã màu ANSI khi `grep` log · Web: "sẵn sàng index" ≠ "đã được index", CrUX vs Lighthouse |

## Phase 4 — Deploy + vận hành ([`phase-4/`](phase-4/))

Viết dần theo [plan Phase 4](../phases/phase-4-plan.md). Phase này gần như không có Rust mới: mỗi bài giải thích **quy trình vận hành (DevOps)** của milestone đó (vì sao làm, các bước, cách tự làm lại, cách kiểm).

| Bài | Milestone | Khái niệm chính |
|---|---|---|
| [M22 — Chạy lại Phase 0 trên VM](phase-4/m22-thu-tren-vm.md) | M22 | Thí nghiệm rẻ nhất trước, swap, công cụ đúng bản ghim, lặp lại để bắt chặn "thỉnh thoảng" · Vận hành: ASN / uy tín IP datacenter, wheel arm64, Security Group, `refused` vs `timed out` · Sau M22: `default_headers`, `HeaderName::from_static`, `collect` thành `HeaderMap` · Web: `Sec-Fetch-*`, dấu vân tay client không khớp |
| [M23b — Khoá truy cập bằng link bí mật](phase-4/m23b-khoa-truy-cap.md) | M23b | `let … else`, lifetime `'a`, `find_map` / `then_some`, `as_deref` · Bảo mật: so sánh thời gian hằng số, cookie `HttpOnly`/`Secure`/`SameSite`, `303` + `no-referrer`, manifest `use-credentials`, thứ tự layer |

## Phase 5 — Mở rộng cho dùng cá nhân ([`phase-5/`](phase-5/))

Viết dần theo [plan Phase 5](../phases/phase-5-plan.md).

| Bài | Milestone | Khái niệm chính |
|---|---|---|
| [M29 — Cập nhật yt-dlp bằng Dependabot](phase-5/m29-dependabot.md) | M29 | `.output()` vs `.status()`, `from_utf8_lossy`, cắt chuỗi theo ký tự, log khi trạng thái đổi · Vận hành: ghim phiên bản, Dependabot (`allow`, `groups`), GitHub Actions trên PR (`paths`, `permissions`), CD qua Render, rollback |
| [M30 — YouTube Shorts](phase-5/m30-youtube-shorts.md) | M30 | `match` slice có `\|` và `?` trong nhánh, tuple làm khoá sắp xếp (`bool`), struct `Copy` + `*`, enum lỗi mới để compiler chỉ chỗ thiếu, `impl AsyncWrite`, enum lỗi phân biệt nguyên nhân, `JoinHandle` + `Drop` → `abort()`, wiremock `Respond` · Web: HTTP `Range` / `206` / `Content-Range`, stdin pipe cho ffmpeg · Vận hành: `COPY --from=<image>`, thử trong container giới hạn như Render |
| [M31 — X (Twitter)](phase-5/m31-x.md) | M31 | Mẫu slice `[_, "status", id, ..]` nối bằng `\|`, `RangeInclusive::contains`, `bool::then` / `then_some`, serde `Value` cho trường đổi kiểu, `.ok()` nuốt lỗi, let chain (`if … && let Some(x) = …`) · Khi không thử thật được: đọc mã nguồn công cụ, SNI và chặn theo tên miền |
| [M32 — Nút xoá ô nhập](phase-5/m32-nut-xoa.md) | M32 | (không có Rust) · Web: sự kiện `input` không chạy khi code tự gán `value`, `hidden` bị CSS `display` đè, huỷ `fetch` bằng `AbortController` và thứ tự `inflight = null` → `abort()` |
| [M33 — Trang YouTube và X](phase-5/m33-trang-youtube-x.md) | M33 | `const` làm mẫu `match`, `panic!` lúc khởi động bắt lỗi của mình, độ dài mảng là một phần của kiểu `[T; N]`, askama `extends` / `block` · Một nguồn sự thật: `site::PAGES` sinh route, footer, sitemap |
| [M34 — Khung song ngữ](phase-5/m34-song-ngu.md) | M34 | `enum` + `Copy`, tự viết extractor bằng `impl FromRequestParts`, `Infallible`, struct literal bắt đủ trường (thiếu bản dịch = lỗi biên dịch), serde `rename_all`, khoá tuple trong `HashMap` và `Borrow`, `LazyLock` + `array::map`, `Response::into_parts` / `from_parts` · Web: open redirect và danh sách trắng, `Vary`, ETag theo nội dung, `Content-Language` |
| [M35 — Nội dung tiếng Anh](phase-5/m35-noi-dung-tieng-anh.md) | M35 | askama: mỗi biến thể enum một template, `macro_rules!` (`ident`, `literal`, `ty`, lặp `$(…)*`), `match` phải đủ nhánh · Test giữ hai bản khớp: không còn chữ có dấu, cùng danh sách `id` |

## Cách đọc

1. Mở file code được nhắc tới bên cạnh bài ghi chú.
2. Làm phần **"Thử tay"** cuối mỗi bài — sửa code, chạy `cargo test`, xem compiler nói gì. Compiler Rust báo lỗi rất kỹ, đọc lỗi là cách học nhanh nhất.
3. Hỏi bất cứ chỗ nào chưa rõ trước khi sang milestone tiếp.

## Tài liệu ngoài (tiếng Anh, miễn phí)

- [The Rust Book](https://doc.rust-lang.org/book/) — sách chính thức, đọc chương 1–10 là đủ cho Phase 1.
- [Rust by Example](https://doc.rust-lang.org/rust-by-example/) — học qua ví dụ ngắn.
- [Rustlings](https://github.com/rust-lang/rustlings) — bài tập nhỏ chạy trong terminal.
