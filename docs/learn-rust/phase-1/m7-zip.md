# M7 — `GET /zip/{token}`: "Tải tất cả" thành một file ZIP

> Code của bài này: [`src/stream/zip.rs`](../../../src/stream/zip.rs), [`src/routes/zip.rs`](../../../src/routes/zip.rs), [`tests/zip_test.rs`](../../../tests/zip_test.rs)

Slideshow TikTok có 29 ảnh + nhạc: tải từng file trên điện thoại rất mệt. M7 gói tất cả thành **một** file ZIP, tạo **ngay trong lúc gửi**: server tải file 1 từ CDN và đẩy thẳng vào ZIP, xong mới tải file 2… Không giữ cả bộ trong RAM, không ghi đĩa.

Đo thật: ZIP slideshow TikTok (30 file, 1,8 MB) **6,2–6,6 s**; carousel IG (6 ảnh, 1,9 MB) **0,6–1,9 s**. Cả hai: `unzip -t` → "No errors detected", Java `ZipInputStream` đọc đủ 30 / 6 file.

Plan định dùng crate `async_zip`, nhưng M7 dùng phương án dự phòng của chính plan: **tự viết** bộ ghi ZIP. Lý do: `async_zip` cần một task ghi riêng + ống nối sang body, khó giữ hai quy tắc từ M6 (lỗi giữa chừng phải cắt kết nối; điện thoại ngắt là dừng ngay). Tự viết thì mọi trạng thái nằm trong body stream, như bản HD ở M6. Và một ZIP không nén đơn giản hơn nhiều người nghĩ.

---

## 1. Một file ZIP "store" trông thế nào

```
[header 01.jpg][…byte của 01.jpg…][phụ lục: CRC + kích thước]
[header 02.jpg][…byte của 02.jpg…][phụ lục: CRC + kích thước]
…
[mục lục: mỗi file một dòng, kèm vị trí bắt đầu][dòng kết thúc]
```

Ví von: cuốn album. Mỗi ảnh có **nhãn đầu** (tên), **ảnh**, rồi **ghi chú cuối** (mã kiểm tra, kích thước — chỉ biết sau khi in xong ảnh). Cuối album là **mục lục**. Phần mềm giải nén đọc mục lục trước để biết có gì, ở trang nào.

"Ghi chú cuối" (*data descriptor*) là chìa khoá để stream: khi gửi header của một ảnh, ta **chưa biết** CRC và kích thước của nó — chúng chỉ có sau byte cuối cùng.

**CRC32** = "dấu vân tay" 4 byte của dữ liệu. Phần mềm giải nén tính lại và so sánh; khác nhau → file hỏng. (crate `crc32fast` tính giúp.)

### Chuyện thật: bản đầu bị Android "chê"

Bản đầu dùng kiểu lưu đơn giản nhất (method 0, *stored*: byte file đặt thẳng vào). `unzip`, Python, crate `zip` đều đọc tốt — nhưng cả ba cùng đọc **mục lục ở cuối file trước**. Thử thêm Java `ZipInputStream` (đọc **từ đầu đến cuối**, kiểu nhiều app Android dùng) thì bị từ chối: *"only DEFLATED entries can have EXT descriptor"*. Lý do: đọc từ đầu, nó gặp header "kích thước = 0, xem phụ lục phía sau" mà không có cách nào biết dữ liệu dừng ở đâu.

Cách sửa: khai báo method 8 (*deflate* — kiểu nén chuẩn của ZIP) nhưng chỉ dùng **khối "không nén"** của chính deflate: cắt file thành từng mẩu ≤ 65 535 byte, mỗi mẩu thêm khung 5 byte (`00`, độ dài, độ dài đảo bit), cuối file thêm khối rỗng `01 00 00 FF FF` = "hết". Người đọc tuần tự nhờ khối cuối đó mà biết file kết thúc. Vẫn không nén gì, chỉ tốn thêm 5 byte mỗi 64 KB (xem `ZipLayout::data`).

Bài học (giống `-xerror` ở M6): ba trình kiểm tra cùng "đồng ý" chưa chắc đã đủ, nếu cả ba **cùng một cách đọc**. Test nên có người đọc khác kiểu.

## 2. Ghi số nhị phân: little-endian, cờ bit

```rust
fn put_u32(out: &mut Vec<u8>, n: u32) {
    out.extend_from_slice(&n.to_le_bytes());   // 0x04034b50 → [0x50, 0x4b, 0x03, 0x04]
}
```

- **Little-endian** = byte **nhỏ** viết trước. ZIP dùng kiểu này; `to_le_bytes()` lo việc đổi.
- Hằng số viết hệ 16 có dấu `_` cho dễ đọc: `0x0403_4b50` (chữ ký "PK\x03\x04" — "PK" là tên tác giả Phil Katz).
- **Cờ bit**: nhiều công tắc bật/tắt gói trong một con số.

```rust
const FLAGS: u16 = (1 << 3) | (1 << 11);   // bật công tắc số 3 (phụ lục) và số 11 (tên UTF-8)
```

`1 << 3` = dịch số 1 sang trái 3 bit = `0b1000`; `|` = gộp các công tắc lại.

- **`as` có thể cắt mất số**: `entry.size as u32` — nếu `size` > 4 tỉ, phần thừa **bị bỏ âm thầm**, không báo lỗi. Vì vậy code giới hạn ZIP dưới ~4 GB (`ZIP32_MAX_BYTES`) **trước**, rồi mới dám `as u32`. Khi dùng `as` để thu nhỏ kiểu số, luôn tự hỏi: "có chắc nó vừa không?"

## 3. `ZipLayout` — struct làm "sổ ghi chép"

`ZipLayout` không sửa dữ liệu ảnh (chỉ đóng khung); nó chủ yếu **ghi sổ**: đã viết bao nhiêu byte (`offset`), file nào đang mở, mục lục đến đâu.

```rust
pub(crate) fn start_entry(&mut self, name: &str) -> Vec<u8>   // trả header để gửi
pub(crate) fn data(&mut self, chunk: &[u8]) -> Vec<u8>         // trả mẩu đã đóng khung deflate để gửi
pub(crate) fn finish_entry(&mut self) -> Vec<u8>               // trả phụ lục để gửi
pub(crate) fn finish(self) -> Vec<u8>                          // trả mục lục + dòng kết thúc
```

- `current: Option<OpenEntry>` = "đang mở file nào" (`None` = không file nào). `self.current.take()` lấy giá trị ra và để lại `None` — đóng file trong một bước.
- `assert!(self.current.is_none(), …)` / `.expect("an entry is open")`: gọi sai thứ tự (ví dụ `data` khi chưa `start_entry`) là **bug của mình**, nên panic với thông báo rõ (quy tắc `expect` ở M4).
- `finish(self)` nhận `self` (không phải `&mut self`): gọi xong là `ZipLayout` **bị tiêu thụ**, compiler cấm dùng tiếp — đúng ý: ZIP đã đóng thì không thêm file được nữa.

Nhờ tách riêng, `ZipLayout` test được **không cần mạng**: test `archive_is_readable_by_the_zip_crate` dựng cả file ZIP trong RAM rồi cho crate `zip` đọc lại.

## 4. `std::mem::replace` — lấy đồ ra khỏi struct đang mượn

```rust
let layout = std::mem::replace(&mut s.layout, ZipLayout::new(0));
layout.finish()   // finish(self) cần SỞ HỮU layout
```

`finish` cần chiếm `layout`, nhưng `layout` nằm trong `s` (mà `s` còn dùng tiếp). Không thể "rút" một trường ra để trống được. `mem::replace` = **đổi chỗ**: đặt một giá trị mới (rỗng) vào, lấy giá trị cũ ra.

## 5. `BoxStream` — "hộp" cho stream

```rust
chunks: BoxStream<'static, Result<Bytes, std::io::Error>>,
// …
let chunks = upstream.bytes_stream().map(…).boxed();
```

Cùng ý tưởng `Box<dyn Future>` ở M5: kiểu thật của stream rất dài và khó viết ra, `.boxed()` bỏ nó vào hộp → một kiểu cố định, đặt được vào trường struct.

## 6. `Vec` làm ngăn xếp

```rust
let mut queue: Vec<ZipEntry> = entries.iter().rev().cloned().collect();  // đảo ngược
queue.pop()                                                              // lấy phần tử CUỐI = file kế tiếp
```

`pop()` lấy từ cuối rất nhanh. Đảo ngược danh sách một lần ở đầu thì `pop()` trả về file theo đúng thứ tự `01, 02, …`.

## 7. Ngày giờ không cần thư viện

ZIP lưu ngày giờ kiểu MS-DOS (2 byte giờ, 2 byte ngày, bước 2 giây, năm 1980–2107). Đổi từ "số giây kể từ 1970" sang ngày tháng năm dùng thuật toán `civil_from_days` (Howard Hinnant) — vài dòng số học:

- `div_euclid` = phép chia "làm tròn xuống" kể cả với số âm (khác `/` của Rust, làm tròn về 0).
- `i64::from(month <= 2)` = `true` → 1, `false` → 0.
- `year.clamp(1980, 2107)` = ép vào khoảng cho phép.

> Chuyện thật: test `dos_dates` từng **fail** — không phải do code sai mà do **tôi tính nhẩm sai** giờ trong kỳ vọng (ghi 06:15, đúng là 07:35). Test bắt cả lỗi của người viết test. Khi test fail, kiểm tra cả hai phía.

## 8. Lỗi giữa chừng = cắt kết nối (lại nữa)

Giống M6, nếu file thứ 5 trong 30 bị lỗi, ta **không** bỏ qua nó rồi đóng ZIP gọn gàng — người dùng sẽ nhận một ZIP mở được nhưng **lặng lẽ thiếu ảnh**. Thay vào đó body trả `Err` → kết nối bị cắt → điện thoại báo "tải lỗi" → người dùng thử lại. Có test cho từng tình huống: file sau trả 404, CDN cắt giữa chừng, vượt `MAX_ZIP_MB`, URL ngoài danh sách CDN.

File **đầu tiên** được mở trước khi gửi header, nên nếu CDN từ chối ngay từ đầu, người dùng vẫn nhận mã lỗi rõ ràng (503, 413…) thay vì một ZIP hỏng.

## 9. Test bằng ba "người đọc" độc lập

Tự viết định dạng file thì phải chứng minh **người khác đọc được**. `files_become_a_valid_zip` kiểm tra cùng một ZIP bằng:

1. crate `zip` (Rust) — kiểm tra từng CRC khi đọc;
2. `unzip -t` (Info-ZIP, nền tảng của nhiều công cụ Linux/Android);
3. `zipfile` của Python;
4. Java `ZipInputStream` (`tests/support/ZipStreamCheck.java`) — đọc **từ đầu đến cuối**, khác hẳn ba bên kia. Chính nó đã phát hiện vấn đề của bản đầu. Nếu máy không có `java`, bước này tự bỏ qua.

Nhiều bên viết độc lập, **nhiều cách đọc** cùng chấp nhận → tự tin hơn nhiều so với chỉ một.

---

## Thử tay

1. **ZIP thật**: `cargo run`, phân tích `https://vt.tiktok.com/ZSs8yMCkY/` bằng `curl` (M5), rồi `curl -o all.zip "localhost:8080<zip_url>"`, `unzip -l all.zip` và `unzip -t all.zip`.
2. **Xem bên trong**: `xxd all.zip | head -4` — tìm chữ ký `504b 0304` ("PK\x03\x04"), tên `01.jpg` ngay sau header 30 byte, rồi khung khối đầu tiên `00 ff ff 00 00` (độ dài 65 535 = `ff ff`, đảo bit = `00 00`).
2b. **Đọc tuần tự**: `java tests/support/ZipStreamCheck.java < all.zip` (cần Java).
3. **Làm hỏng CRC**: trong `finish_entry`, tạm đổi `put_u32(c, crc);` (dòng trong mục lục) thành `put_u32(c, crc ^ 1);`. Chạy `cargo test --lib zip` — ai phát hiện, thông báo gì? (Xong thì trả lại.)
4. **`as` cắt số**: chạy thử trong một test nhỏ: `assert_eq!(5_000_000_000u64 as u32, 705_032_704);` — vì sao lại ra số đó?
5. **Ngắt giữa chừng**: tải ZIP slideshow bằng `curl`, bấm Ctrl+C sau 1 giây, xem log server: còn dòng `zip entry` nào xuất hiện sau đó không?

## Tự kiểm tra

- Vì sao ZIP stream cần "data descriptor" sau mỗi file?
- File thứ 10 trong 30 bị CDN trả 404: người dùng nhận được gì? Vì sao không bỏ qua file đó cho tiện?
- `finish(self)` khác `finish(&mut self)` ở điểm nào? Vì sao chọn `self`?
- Vì sao cần giới hạn ZIP dưới 4 GB?
