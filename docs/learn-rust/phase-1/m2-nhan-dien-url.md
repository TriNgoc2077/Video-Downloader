# M2 — Nhận diện & chuẩn hoá URL

> Code của bài này: [`src/platform.rs`](../../../src/platform.rs), [`tests/platform_test.rs`](../../../tests/platform_test.rs)

M2 làm "người gác cổng": người dùng dán một chuỗi bất kỳ → server quyết định **có nhận không**, **thuộc nền tảng nào**, **là video / ảnh / bài viết**, và trả về một URL "sạch" (bỏ tham số theo dõi, một tên miền thống nhất). Link rút gọn (`vt.tiktok.com/…`) thì được mở ra trước.

```
"  http://m.facebook.com/watch/?v=123&mibextid=abc  "
        │ normalize()  — không cần mạng
        ▼
https://www.facebook.com/watch?v=123   (Facebook, Video)

"https://vt.tiktok.com/ZSs8yMCkY/"
        │ normalize()  → ShortLink
        │ expand()     → hỏi vt.tiktok.com "chuyển đi đâu?" (1 request, không đi theo)
        │               → kiểm tra địa chỉ mới có trong whitelist không, rồi mới tính tiếp
        ▼
https://www.tiktok.com/@i_miss.h/photo/7665534225449241877   (TikTok, Photo)
```

**Vì sao phải kỹ như vậy? — SSRF.** Server của mình có thể truy cập những chỗ người ngoài không vào được (ví dụ `http://169.254.169.254/` trên cloud chứa khoá bí mật của máy ảo). Nếu kẻ xấu đưa một link rút gọn "chuyển hướng" tới đó và server ngây thơ đi theo, server sẽ tự đi lấy bí mật hộ họ. Vì vậy: **mỗi bước chuyển hướng đều phải kiểm tra trước khi kết nối**.

---

## 1. `String` và `&str` — "sở hữu" và "mượn"

Rust có hai kiểu chuỗi hay gặp:

| Kiểu | Ví von | Khi nào dùng |
|---|---|---|
| `String` | Cuốn sách **của mình** — sửa, giữ, cho người khác được | Khi cần giữ lại hoặc tạo chuỗi mới |
| `&str` | Cuốn sách **mượn** — chỉ đọc, phải trả | Tham số hàm chỉ cần đọc |

```rust
pub fn normalize(input: &str) -> Result<NormalizedUrl, AppError>  // chỉ cần đọc → mượn
let host = host.to_string();                                       // tạo bản sở hữu riêng
format!("https://{input}")                                          // tạo String mới
```

Chuỗi viết thẳng trong code (`"www.tiktok.com"`) có kiểu `&'static str` — "mượn mãi mãi", vì nó nằm sẵn trong file chương trình. Nhờ vậy bảng `ALLOWED_HOSTS` không tốn bộ nhớ cấp phát khi chạy.

## 2. `const`, tuple và slice — bảng dữ liệu cố định

```rust
const ALLOWED_HOSTS: &[(&str, Platform)] = &[
    ("instagram.com", Platform::Instagram),
    ("vt.tiktok.com", Platform::TikTok),
    // ...
];
```

- `const` = hằng số, biết lúc biên dịch.
- `(&str, Platform)` = **tuple**: một cặp giá trị, không cần đặt tên trường.
- `&[ ... ]` = **slice**: "một dãy phần tử", không quan tâm dài bao nhiêu.

Danh sách host viết **tường minh** (không dùng "mọi subdomain của facebook.com") — đọc là biết chính xác nhận gì. `l.facebook.com` cố ý **không** có, vì nó chuyển hướng tới bất kỳ trang nào.

## 3. Iterator — xử lý danh sách theo dây chuyền

Thay vì vòng `for` + biến tạm, Rust hay viết thành một "dây chuyền" các bước:

```rust
let platform = ALLOWED_HOSTS
    .iter()                                        // đi qua từng phần tử
    .find(|(allowed, _)| *allowed == host)         // tìm phần tử đầu tiên khớp → Option
    .map(|(_, platform)| *platform)                // lấy phần Platform
    .ok_or_else(|| unsupported(format!(...)))?;    // None → lỗi; Some(x) → x
```

Đọc từ trên xuống như câu tiếng Việt: "duyệt bảng, tìm host khớp, lấy nền tảng, không có thì báo lỗi". Một ví dụ khác trong `clean_query`:

```rust
let kept: Vec<(String, String)> = url
    .query_pairs()                                         // các cặp ?name=value
    .filter(|(name, _)| kept_names.contains(&name.as_ref())) // chỉ giữ tên trong danh sách
    .map(|(name, value)| (name.into_owned(), value.into_owned()))
    .collect();                                            // gom lại thành Vec
```

Iterator **lười**: không bước nào chạy cho tới khi gặp `collect()` / `find()`… Và compiler biên dịch dây chuyền này nhanh ngang vòng `for` viết tay.

## 4. `match` trên slice — đọc đường dẫn bằng "hình dạng"

Đường dẫn `/@user/video/123` được cắt thành `["@user", "video", "123"]`, rồi so **hình dạng**:

```rust
match segments.as_slice() {
    [user, "video", _, ..] if user.starts_with('@') => UrlKind::Video,
    ["reel" | "reels" | "tv", _, ..]                 => UrlKind::Video,
    ["p", _, ..] | [_, "p", _, ..]                  => UrlKind::Post,
    _                                                => UrlKind::Unknown,
}
```

| Ký hiệu | Nghĩa |
|---|---|
| `"video"` | phần tử phải đúng là chữ này |
| `user` | phần tử bất kỳ, **đặt tên** để dùng tiếp |
| `_` | phần tử bất kỳ, không cần tên |
| `..` | "còn bao nhiêu phần tử nữa cũng được" |
| `"reel" \| "tv"` | một trong các lựa chọn |
| `if ...` | điều kiện phụ (guard) |
| `_` cuối cùng | mọi trường hợp còn lại |

Nhớ ở M1: `match` bắt buộc phủ **mọi** trường hợp — quên `_` cuối là compiler báo ngay.

## 5. Trường riêng tư — "có giấy này là đã được kiểm tra"

```rust
pub struct NormalizedUrl {
    url: Url,           // không có `pub`
    platform: Platform,
    kind: UrlKind,
}
```

Struct là `pub` nhưng các trường **không** `pub` → code bên ngoài `platform.rs` **không tự tạo được** `NormalizedUrl`, chỉ nhận được nó từ `normalize()` / `resolve()`. Vậy hàm nào nhận tham số `NormalizedUrl` (extractor ở M3, cache ở M5) có thể **yên tâm** URL đã qua kiểm tra — không cần kiểm lại. Đọc giá trị qua các hàm "getter": `link.url()`, `link.kind()`.

Ví von: giống tấm vé đã đóng dấu ở cổng — vào trong không ai hỏi lại.

## 6. `mut` và `&mut` — cho phép sửa

Mặc định biến trong Rust **không sửa được**. Muốn sửa phải nói rõ:

```rust
fn normalize_url(mut url: Url) -> ... {   // "tôi sẽ sửa url này"
    url.set_fragment(None);
    clean_query(&mut url, platform);       // cho hàm khác MƯỢN ĐỂ SỬA
}

fn clean_query(url: &mut Url, platform: Platform) { ... }
```

- `&url` = cho mượn để **đọc** (nhiều người đọc cùng lúc được).
- `&mut url` = cho mượn để **sửa** (chỉ một người tại một thời điểm).

Luật "một người sửa HOẶC nhiều người đọc" là trái tim của Rust: compiler kiểm tra lúc biên dịch, nên không có chuyện hai chỗ cùng sửa một dữ liệu làm hỏng nhau.

## 7. Trait tự định nghĩa + bản giả để test

Mở link rút gọn cần mạng, nhưng test thì không nên phụ thuộc mạng. Giải pháp: định nghĩa một **trait** (M1: trait ≈ interface) mô tả "việc cần làm", rồi có **hai bản cài đặt**:

```rust
pub trait Redirects {
    // "Gửi 1 request tới url, KHÔNG đi theo chuyển hướng, cho biết nó muốn chuyển tới đâu."
    fn next_location(&self, url: &Url)
        -> impl Future<Output = Result<Option<Url>, AppError>> + Send;
}

impl Redirects for HttpRedirects { async fn next_location(...) { /* reqwest thật */ } }
impl Redirects for FakeRedirects { async fn next_location(...) { /* tra bảng có sẵn */ } }  // chỉ trong test
```

Hàm `expand` nhận **bất kỳ** thứ gì cài đặt trait đó:

```rust
pub async fn expand(link: NormalizedUrl, redirects: &impl Redirects) -> ...
```

`&impl Redirects` = "cho tôi mượn một thứ biết làm `Redirects`, là gì cũng được". Code chạy thật đưa `HttpRedirects`, test đưa `FakeRedirects` — logic kiểm tra whitelist **giống hệt** nhau.

Dòng `impl Future<Output = ...> + Send` trông đáng sợ nhưng nghĩa đơn giản: "hàm này là async, trả về `Result<...>`, và chạy được trên nhiều luồng (`Send`)". Khi cài đặt thì cứ viết `async fn` bình thường.

## 8. Builder — dựng đối tượng từng bước

```rust
let client = reqwest::Client::builder()
    .redirect(Policy::none())   // KHÔNG tự đi theo chuyển hướng — mình tự làm, có kiểm tra
    .timeout(timeout)
    .user_agent(USER_AGENT)
    .build()?;
```

Mẫu "builder" rất phổ biến trong Rust: thay vì một hàm khởi tạo có 10 tham số, ta gọi nối từng tuỳ chọn rồi `.build()`. Client được tạo **một lần** và dùng lại (nó giữ sẵn các kết nối — "connection pool").

## 9. `Mutex` trong bản giả — sửa dữ liệu khi chỉ được mượn đọc

`FakeRedirects` cần **ghi lại** mọi URL nó được hỏi, để test kiểm tra "URL độc hại không bao giờ được gọi tới". Nhưng hàm trong trait chỉ nhận `&self` (mượn đọc). Cách giải: bọc danh sách trong `Mutex`:

```rust
requested: Mutex<Vec<String>>,
// ...
self.requested.lock().unwrap().push(url.to_string());
```

`Mutex` = cái phòng có khoá: muốn sửa đồ bên trong phải `lock()` (lấy chìa), sửa xong tự trả chìa. Nhờ vậy sửa được dù chỉ có `&self`, mà vẫn an toàn khi nhiều luồng.

## 10. Test: dạng bảng, wiremock, `#[ignore]`

- **Test dạng bảng** (`normalize_table`): một danh sách 43 cặp *(đầu vào, kết quả mong đợi)*, một vòng `for` kiểm tra hết. Thêm ca mới = thêm 1 dòng. Khi sai, thông báo in rõ đầu vào nào hỏng.
- **wiremock** (`tests/platform_test.rs`): dựng một **server HTTP giả** ngay trong test, ra lệnh "gặp `/short` thì trả 301 tới `/target`", và `.expect(0)` = "`/target` **không được** ai gọi tới" — nếu bị gọi, test fail. Đây là cách chứng minh server không đi theo chuyển hướng bừa.
- **`#[ignore]`**: test cần Internet (`live_tiktok_short_link`) không chạy mặc định. Chạy riêng bằng `cargo test -- --ignored`.

---

## Thử tay

1. **Xem chuẩn hoá hoạt động**: thêm một ca vào `normalize_table` trong `src/platform.rs`, ví dụ link IG bạn copy từ điện thoại (có `?igsh=…`). Đoán kết quả, rồi `cargo test platform`.
2. **Phá whitelist**: thêm `("l.facebook.com", Platform::Facebook),` vào `ALLOWED_HOSTS` rồi chạy `cargo test`. Test nào fail, thông báo nói gì? Vì sao đó là lỗ hổng? (Xong thì xoá.)
3. **Cảm nhận `match` slice**: xoá dòng `["p", _, ..] | [_, "p", _, ..] => UrlKind::Post,` rồi chạy test. Ca nào đổi từ `Post` sang `Unknown`?
4. **Cảm nhận `&mut`**: trong `normalize_url`, đổi `clean_query(&mut url, platform)` thành `clean_query(&url, platform)`. Đọc lỗi compiler.
5. **Chạy test thật**: `cargo test --test platform_test -- --ignored` — mở link `vt.tiktok.com` mẫu qua mạng thật.

## Tự kiểm tra

- Vì sao các trường của `NormalizedUrl` không để `pub`?
- `expand` kiểm tra URL đích **trước** hay **sau** khi gửi request tới nó? Vì sao thứ tự này quan trọng?
- Tại sao dùng trait `Redirects` thay vì gọi `reqwest` thẳng trong `expand`?
- Khác nhau giữa `&url` và `&mut url`?
