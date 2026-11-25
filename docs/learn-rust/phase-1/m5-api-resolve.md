# M5 — `POST /api/resolve` + cache

> Code của bài này: [`src/routes/api.rs`](../../../src/routes/api.rs), [`src/cache.rs`](../../../src/cache.rs), [`src/lib.rs`](../../../src/lib.rs) (`AppState`), [`src/extractor/mod.rs`](../../../src/extractor/mod.rs) (`DynExtractor`), [`tests/api_test.rs`](../../../tests/api_test.rs)

M5 nối mọi thứ từ M2–M4 thành **API đầu tiên dùng được**:

```
POST /api/resolve {"url": "https://www.instagram.com/reel/…?igsh=abc"}
  │ M2  platform::resolve   kiểm tra, làm sạch, mở link rút gọn
  │ M5  cache               đã có trong 10 phút qua? → trả luôn
  │ M3  extractor           chưa có → yt-dlp / gallery-dl (một lần dù nhiều người hỏi)
  │ M4  tokens              mỗi lựa chọn tải → một token /dl/<token>; cả bài → /zip/<token>
  ▼
200 {"platform": "instagram", "items": [{"formats": [{"label": "HD", "download_url": "/dl/…"}]}], "expires_in": 3600}
```

Chạy thật với một reel IG: lần đầu **2,4 giây** (yt-dlp), lần sau (cùng bài, khác `?igsh=`) **10 mili giây** (cache).

Thử ngay:

```bash
cargo run
# terminal khác:
curl -s -X POST localhost:8080/api/resolve -H 'content-type: application/json' \
     -d '{"url":"https://www.instagram.com/reel/Dfre2NUSl2m/"}' | python3 -m json.tool
```

---

## 1. Trait object `dyn` — "một hộp chứa bất kỳ extractor nào"

`AppState` phải giữ **một** extractor, nhưng chạy thật là `Router<YtDlp, GalleryDl>`, còn test là `FakeExtractor`. Có hai cách:

| Cách | Viết | Đánh đổi |
|---|---|---|
| Generic | `AppState<E: Extractor>` | Mọi handler (M6–M8) đều phải mang theo `<E>` |
| Trait object | `Arc<dyn DynExtractor>` | Một chỗ phức tạp, còn lại đơn giản ← **chọn cách này** |

`dyn Trait` = "một giá trị nào đó cài trait này, kiểu cụ thể chỉ biết lúc chạy". Ví von: ổ cắm điện — cắm máy nào cũng được, miễn đúng chuẩn phích.

**Vấn đề:** `Extractor::extract` trả về `impl Future` — mỗi extractor trả về **một kiểu future khác nhau**, kích thước khác nhau. `dyn` cần mọi thứ có cùng "hình dạng". Giải pháp: bỏ future vào `Box` (cấp phát trên heap), thì kiểu trả về luôn là `Box<…>`:

```rust
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

pub trait DynExtractor: Send + Sync {
    fn extract_boxed<'a>(&'a self, url: &'a NormalizedUrl)
        -> BoxFuture<'a, Result<MediaInfo, ExtractError>>;
}
```

- `Box::pin(future)` = đặt future lên heap và "ghim" nó lại (`Pin`): future async có thể chứa con trỏ trỏ vào chính nó, nên không được dời chỗ sau khi bắt đầu chạy. Chỉ cần nhớ: **future đặt trong `Box` để dùng với `dyn` thì luôn đi kèm `Pin`**, và `Box::pin(...)` lo cả hai.
- `pub type` = đặt tên ngắn cho một kiểu dài (type alias).

## 2. Blanket impl — cài trait cho "mọi kiểu thoả điều kiện"

```rust
impl<E: Extractor + Send + Sync> DynExtractor for E {
    fn extract_boxed<'a>(&'a self, url: &'a NormalizedUrl) -> BoxFuture<'a, ...> {
        Box::pin(self.extract(url))
    }
}
```

Đọc là: "**Mọi** kiểu `E` đã là `Extractor` thì tự động là `DynExtractor`". Không ai phải cài `DynExtractor` bằng tay; `YtDlp`, `Router`, `FakeExtractor`, và cả extractor viết sau này đều có sẵn.

Rồi Rust tự **ép kiểu** khi cần:

```rust
let fake: Arc<FakeExtractor> = Arc::new(FakeExtractor::ok(info));
AppState::with_extractor(config, fake.clone())   // tham số kiểu Arc<dyn DynExtractor>: tự chuyển
fake.calls()                                     // test vẫn giữ bản Arc<FakeExtractor> để đếm
```

## 3. Handler axum: tham số = "extractor" của axum

```rust
pub async fn resolve(
    State(state): State<AppState>,                         // lấy AppState dùng chung
    body: Result<Json<ResolveRequest>, JsonRejection>,     // đọc body thành struct
) -> Result<Json<ResolveResponse>, AppError> { ... }
```

- Mỗi tham số của handler là một **extractor của axum** (khác "extractor" yt-dlp của mình!): axum nhìn kiểu tham số để biết lấy gì từ request.
- `State(state)` là **destructuring** ngay trong tham số: `State` là struct bọc một giá trị, viết `State(state)` để lấy giá trị bên trong ra luôn. Cùng kiểu: `let Json(request) = ...;`.
- Bọc trong `Result<Json<…>, JsonRejection>`: nếu body hỏng, axum **không tự trả lỗi** (dạng chữ thường, sai định dạng §14) mà đưa lỗi cho mình xử lý → mình đổi thành `INVALID_URL` dạng JSON.
- Kiểu trả về `Result<Json<…>, AppError>`: `Ok` → 200 + JSON; `Err` → `AppError` tự thành response lỗi (M1). Nhờ vậy dùng được `?` khắp handler.

## 4. Kiểu response riêng — không lộ bí mật

`MediaInfo` có `Serialize`, gửi thẳng thì tiện… và **lộ** URL CDN + cookie TikTok, phá thiết kế token. Nên `api.rs` có struct riêng (`ResolveResponse`, `ItemResponse`, `FormatResponse`) chỉ chứa thứ được phép, và test `response_never_reveals_cdn_urls_or_cookies` đọc toàn bộ body để chắc chắn.

Một thuộc tính serde mới:

```rust
#[serde(skip_serializing_if = "Option::is_none")]
pub zip_url: Option<String>,      // None → không có trường "zip_url" trong JSON
```

## 5. Cache "single-flight" với moka

```rust
self.inner
    .try_get_with(key, async { extractor.extract_boxed(url).await.map(Arc::new) })
    .await
```

`try_get_with` = "có thì đưa, chưa có thì chạy đoạn async này để tạo — và nếu 10 request cùng hỏi một khoá lúc đang tạo, chỉ **một** request chạy, 9 request kia **chờ chung kết quả**". Ví von: 10 người cùng hỏi đường; một người đi xem bản đồ, 9 người đứng đợi nghe lại.

- Kết quả `Ok` được lưu 10 phút; `Err` **không** lưu (lần sau thử lại).
- Lỗi được chia cho mọi người chờ dưới dạng `Arc<ExtractError>` (dùng chung). Mỗi request cần bản riêng để đổi thành `AppError` → `(*shared).clone()`: `*` lấy giá trị bên trong `Arc`, `.clone()` sao chép.
- Giá trị lưu là `Arc<MediaInfo>`: lấy ra chỉ tăng bộ đếm, không sao chép cả danh sách format.

**Huỷ giữa chừng:** điện thoại người đầu tiên mất mạng → request của họ bị huỷ → yt-dlp của họ bị kill (M3). Người đang chờ có bị treo không? Test `waiter_survives_when_the_first_request_is_cancelled` kiểm chứng: không — moka cho người chờ tự chạy lại.

## 6. Trả về nhiều giá trị: tuple

```rust
pub async fn get_or_extract(...) -> Result<(Arc<MediaInfo>, bool), ExtractError>
let (info, cache_hit) = state.cache.get_or_extract(&url, &state.extractor).await?;
```

Không cần tạo struct chỉ để trả 2 giá trị; tuple + destructuring là đủ.

## 7. `bool::then` — điều kiện thành `Option`

```rust
(entries.len() >= 2).then(|| Job::Zip { filename: zip_name(info), entries })
```

`true` → `Some(…)`, `false` → `None`. Gọn hơn `if … { Some(…) } else { None }`. Closure `||` chỉ chạy khi điều kiện đúng.

## 8. Log có cấu trúc

```rust
tracing::info!(platform = ?info.platform, kind = ?url.kind(), items = info.items.len(), cache_hit, "resolved");
```

Ra: `resolved platform=Instagram kind=Video items=1 cache_hit=true`. Mỗi trường là cặp tên=giá trị (sau này lọc/đếm được, ví dụ tỉ lệ cache hit). `?x` = in bằng `Debug`; `cache_hit` một mình = trường cùng tên với biến. **Không bao giờ** log token, `Job`, `Remote` (chứa cookie).

## 9. Test bất đồng bộ: chạy song song, huỷ, giới hạn thời gian

```rust
let first = tokio::spawn(async move { resolve(&app, TT_VIDEO).await });  // chạy nền
first.abort();                                                          // huỷ giữa chừng
tokio::time::timeout(Duration::from_secs(3), second).await              // chờ tối đa 3s
    .expect("the waiting request hung");
```

- `Router` của axum `Clone` được (rẻ) → mỗi task một bản, cùng chung `AppState`.
- `.oneshot(request)` (từ `tower::ServiceExt`) gửi một request vào app **trong bộ nhớ**, không mở cổng mạng (như M1).
- Luôn bọc thứ "có thể treo" trong `timeout` — test treo còn tệ hơn test fail.

---

## Thử tay

1. **Cache bằng mắt**: chạy `cargo run`, gọi `curl` ở trên 2 lần, xem log `cache_hit=false` rồi `cache_hit=true`. Thêm `?igsh=xyz` vào link — vẫn hit không?
2. **Body sai**: `curl -s -X POST localhost:8080/api/resolve -d 'abc'` → xem lỗi JSON. Thử đổi tham số `body: Result<Json<…>, JsonRejection>` thành `Json(request): Json<ResolveRequest>` (và bỏ dòng `map_err`), chạy `cargo test --test api_test bad_request` — axum trả gì?
3. **Bỏ single-flight**: trong `cache.rs`, thay `try_get_with(...)` bằng: gọi thẳng `extractor.extract_boxed(url).await`, rồi `self.inner.insert(key, info.clone()).await`. Chạy `cargo test --test api_test simultaneous` — `calls()` là bao nhiêu? (Xong thì trả lại.)
4. **Rò rỉ**: trong `api.rs`, tạm thêm trường `debug: String` vào `FormatResponse` với giá trị `format!("{:?}", format.source)`. Chạy `cargo test --test api_test never_reveals`. (Xong thì xoá.)
5. **`dyn`**: trong `lib.rs`, đổi `pub extractor: SharedExtractor` thành `pub extractor: Arc<dyn Extractor>`. Đọc lỗi compiler (gợi ý: "dyn compatible").

## Tự kiểm tra

- Vì sao `AppState` giữ `Arc<dyn DynExtractor>` chứ không phải `Arc<dyn Extractor>`?
- 10 người dán cùng một link cùng lúc: yt-dlp chạy mấy lần? Nếu người đầu tiên tắt app thì sao?
- Vì sao lỗi (ví dụ bài riêng tư) không được lưu vào cache?
- Response có chứa URL CDN nào không? Cái nào được phép, vì sao?
