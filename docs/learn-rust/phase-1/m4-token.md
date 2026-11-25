# M4 — Token tải & tên file an toàn

> Code của bài này: [`src/token.rs`](../../../src/token.rs), [`src/filename.rs`](../../../src/filename.rs), [`src/config.rs`](../../../src/config.rs) (phần `TOKEN_KEY`), [`tests/token_size_test.rs`](../../../tests/token_size_test.rs)

Sau khi phân tích link (M3), server có danh sách URL CDN + header + cookie. Nhưng **không được đưa thẳng** những thứ đó cho trình duyệt: người ta sẽ sửa URL để biến server thành "máy tải hộ" mọi trang web. Giải pháp ở M4 là token: một **phong bì niêm phong** mà chỉ server mở được.

```
Job { File{source, filename, kind} | Zip{filename, entries} }
   │ JSON  {"v":1,"exp":1800003600,"job":{...}}
   │ nén deflate           token TikTok ~1,5 KB → 1,1 KB   (ZIP 29 ảnh: ~14,8 KB → 2,9 KB)
   │ mã hoá XChaCha20-Poly1305 với TOKEN_KEY
   │ base64url             → dùng được ngay trong đường dẫn /dl/<token>
   ▼
"AQx3k9…"  (1–3 KB)
```

Độ dài thật đo được (URL CDN thật từ Phase 0): TikTok video **1 128** ký tự, ZIP 29 ảnh TikTok **2 855** ký tự.

---

## 1. Mã hoá có xác thực (AEAD) — giải thích không cần toán

Ví von: **phong bì có tem niêm phong**.

| Khái niệm | Ví von | Trong code |
|---|---|---|
| Khoá (key, 32 byte) | Con dấu riêng của server | `TOKEN_KEY` trong `.env` |
| Mã hoá | Bỏ thư vào phong bì đục, không ai đọc được | `encrypt` |
| Tag xác thực (16 byte) | Tem niêm phong: sửa 1 chữ là rách tem | nằm cuối ciphertext |
| Nonce (24 byte ngẫu nhiên) | Số seri riêng cho từng phong bì | `XNonce::generate()` |

"Có xác thực" nghĩa là **giải mã cũng là kiểm tra**: đổi một bit bất kỳ → `decrypt` trả lỗi, không bao giờ trả về dữ liệu sai. Test `changing_any_byte_is_detected` lật lần lượt **từng byte** của token (vài trăm trường hợp: byte định dạng, nonce, ciphertext, tag) và kiểm tra tất cả đều bị từ chối.

Thứ tự các bước kiểm tra khi mở token cũng có chủ ý: việc rẻ làm trước (độ dài, base64), việc đắt làm sau (giải mã, giải nén). "Hết hạn" kiểm tra **cuối cùng**: chỉ token *thật* mới được báo 410 "hết hạn" (giao diện sẽ tự phân tích lại); token giả mạo luôn là 400.

> Không tự viết thuật toán mã hoá. Dự án dùng crate `chacha20poly1305` của nhóm RustCrypto — chỉ ghép các bước lại cho đúng.

## 2. Tự cài trait `FromStr` — để `.parse()` hiểu kiểu của mình

M1 đã dùng `"9000".parse::<u16>()`. Kiểu tự định nghĩa cũng làm được, bằng cách cài trait `FromStr`:

```rust
impl FromStr for TokenKey {
    type Err = KeyError;                       // kiểu lỗi khi đọc sai
    fn from_str(text: &str) -> Result<Self, KeyError> {
        let bytes = STANDARD.decode(text.trim()).map_err(|_| KeyError::NotBase64)?;
        let key = Key::try_from(bytes.as_slice())
            .map_err(|_| KeyError::WrongLength(bytes.len()))?;
        Ok(Self(key))
    }
}

let key: TokenKey = raw.parse()?;              // giờ dùng được như số
```

`type Err = KeyError;` là **associated type**: mỗi kiểu cài `FromStr` tự chọn kiểu lỗi của mình.

## 3. Tự viết `Debug` để giấu bí mật

`#[derive(Debug)]` in **mọi** trường. Với khoá bí mật thì nguy hiểm: một dòng `tracing::debug!(?config)` là khoá nằm trong log. Nên ta tự viết:

```rust
impl fmt::Debug for TokenKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("TokenKey(***)")
    }
}
```

`Config` vẫn `#[derive(Debug)]` như cũ; khi in tới trường `token_key` nó gọi hàm trên. Cùng tinh thần: lỗi đọc `TOKEN_KEY` sai chỉ ghi `<hidden>`, không in giá trị (có test `bad_token_key_error_does_not_leak_it`).

## 4. Struct "mượn" để serialize, struct "sở hữu" để deserialize

```rust
#[derive(Serialize)]
struct Sealed<'a> { v: u8, exp: u64, job: &'a Job }   // MƯỢN job — không cần copy

#[derive(Deserialize)]
struct Opened { v: u8, exp: u64, job: Job }           // SỞ HỮU job — dữ liệu mới tạo ra
```

Khi tạo token, `job` đã có sẵn ở chỗ người gọi → chỉ cần mượn để đọc (lifetime `'a`, gặp ở M3). Khi mở token, `job` được **tạo mới** từ JSON → phải là chủ sở hữu. Hai hướng, hai struct — rất hay gặp với serde.

## 5. Làm việc với byte: `Vec<u8>`, `split_first`, `split_at`

```rust
let Some((&format, rest)) = bytes.split_first() else { return Err(...) };  // byte đầu + phần còn lại
let (nonce, ciphertext) = rest.split_at(NONCE_LEN);                        // cắt đôi tại vị trí 24
```

Các hàm này **không copy**: chúng trả về các slice (`&[u8]`) trỏ vào cùng vùng nhớ. Nhưng nhớ kiểm tra độ dài trước: `split_at(24)` trên slice ngắn hơn 24 sẽ **panic** — vì vậy có dòng `if rest.len() < NONCE_LEN { return Err(...) }` ngay trước.

Trong test: `tampered[i] ^= 0x01;` — `^` là phép XOR, ở đây dùng để lật bit cuối cùng của byte thứ `i`.

## 6. Chuỗi UTF-8: byte ≠ ký tự

Rust lưu `String` dạng UTF-8. `"a".len()` = 1, nhưng `"ệ".len()` = **3** và `"🌸".len()` = **4** — `len()` đếm **byte**, không đếm ký tự.

Điện thoại giới hạn tên file 255 **byte**, nên cắt theo byte. Nhưng cắt bừa có thể rơi vào **giữa** một chữ "ệ" → chuỗi hỏng; Rust không cho phép điều đó (sẽ panic). Cách đúng:

```rust
let mut end = max;
while !text.is_char_boundary(end) {   // lùi lại tới ranh giới ký tự gần nhất
    end -= 1;
}
&text[..end]
```

Muốn đếm ký tự thì dùng `text.chars().count()` (như `TITLE_MAX_CHARS` ở M3).

## 7. Chống "tên file độc"

Tiêu đề bài viết do **bất kỳ ai** đặt. `filename.rs` xử lý:

| Mối nguy | Ví dụ | Xử lý |
|---|---|---|
| Đường dẫn | `../../etc/passwd` | bỏ `/ \`, bỏ `.` ở đầu → `etc passwd` |
| Chèn header | `a\r\nSet-Cookie: x=1` | bỏ ký tự xuống dòng |
| Đổi chiều chữ | `photo‮gpj.exe` (U+202E) hiển thị thành `photoexe.jpg` | bỏ ký tự vô hình |
| Đuôi giả | tiêu đề `evil.exe` | đuôi thật luôn lấy từ `Format.ext`, gắn cuối: `evil.exe - 720p.mp4` |
| Tên quá dài | 500 chữ "ệ" | cắt ≤ 150 byte |

Lọc ký tự dùng `matches!` với **khoảng ký tự**:

```rust
matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{FEFF}')
```

Header gửi cho trình duyệt có 2 bản tên: `filename="..."` (chỉ ASCII, cho máy cũ) và `filename*=UTF-8''%E1%BA%A2nh...` (tiếng Việt đầy đủ, mã hoá `%XX`). Bảng ký tự được phép (`ATTR_CHAR_ESCAPES`) dựng bằng cách gọi nối `.remove(b'!')…` ngay trong một `const` — các hàm đó là `const fn`, chạy lúc **biên dịch**.

## 8. `expect` — khi nào được phép "panic"

M1 nói: dùng `?` thay `.unwrap()`. Nhưng có chỗ lỗi **không thể xảy ra** theo logic chương trình:

```rust
let json = serde_json::to_vec(&sealed).expect("our types always serialize");
```

Kiểu của mình toàn chuỗi/số → serialize không bao giờ lỗi. Bắt người gọi xử lý một lỗi không bao giờ xảy ra chỉ làm code rối. `expect("lý do")` ghi rõ **vì sao** ta chắc chắn; nếu có ngày sai, thông báo panic sẽ chỉ đúng chỗ.

Quy tắc: lỗi do **dữ liệu bên ngoài** (token người dùng gửi, JSON của yt-dlp) → luôn `Result`. Lỗi chỉ có thể do **bug của chính mình** → `expect` có lý do được.

## 9. Đưa "thời gian" vào làm tham số để test

```rust
pub fn open(&self, token: &str) -> Result<Job, AppError> {
    self.open_at(token, unix_now())           // chạy thật: giờ hiện tại
}
pub fn open_at(&self, token: &str, now: u64) -> Result<Job, AppError> { ... }
```

Test hết hạn không cần chờ 60 phút: `tokens.open_at(&token, NOW + TTL + 1)`. Cùng ý tưởng với `Config::from_lookup` ở M1 (đưa môi trường giả vào) và trait `Redirects` ở M2 (đưa mạng giả vào): **thứ gì khó kiểm soát thì nhận nó làm tham số**.

## 10. `#[allow(...)]` có giải thích

Clippy cảnh báo `Job::File` lớn hơn `Job::Zip` vài trăm byte. Lời khuyên chung là `Box` biến thể lớn, nhưng `Job` chỉ sống một thoáng lúc tạo/mở token. Khi không làm theo clippy, **ghi lý do** ngay trên dòng `#[allow(clippy::large_enum_variant)]` để người đọc sau hiểu đây là quyết định, không phải quên.

---

## Thử tay

1. **Xem token**: thêm `println!("{token}");` vào test `round_trip` (`src/token.rs`), chạy `cargo test --lib round_trip -- --nocapture`. Chạy 2 lần — token có giống nhau không? Vì sao (gợi ý: nonce)?
2. **Đo token thật**: `cargo test --test token_size_test -- --include-ignored --nocapture` (cần thư mục `spikes/phase0/out/` từ Phase 0).
3. **Bỏ nén**: trong `issue_at`, thay `compress_to_vec(&json, 9)` bằng `json.clone()` và trong `open_at` thay bước giải nén bằng `compressed`. Chạy lại bước 2 — ZIP 29 ảnh dài bao nhiêu? (Xong thì trả lại.)
4. **Tạo khoá thật**: `openssl rand -base64 32`, dán vào `TOKEN_KEY=` trong `.env`. Thử dán khoá sai (xoá vài ký tự) rồi `cargo run` — thông báo lỗi có lộ khoá không?
5. **UTF-8**: trong `filename.rs`, tạm đổi `truncate_bytes` thành `&text[..max.min(text.len())]` rồi chạy `cargo test --lib filename`. Đọc thông báo panic.

## Tự kiểm tra

- Vì sao người dùng không thể sửa token để server tải một URL khác?
- Token bị sửa **và** đã quá hạn thì nhận lỗi gì? Vì sao không phải "hết hạn"?
- `TOKEN_KEY_PREVIOUS` dùng để làm gì? Chuyện gì xảy ra nếu đổi `TOKEN_KEY` mà không đặt nó?
- `"🌸".len()` bằng bao nhiêu? Vì sao tên file cắt theo byte mà tiêu đề (M3) cắt theo ký tự?
