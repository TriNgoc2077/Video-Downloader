# M12 — Kết quả & tải từng file

> Code của bài này: [`src/routes/pages.rs`](../../../src/routes/pages.rs) (`html_errors_for_browsers`), [`src/error.rs`](../../../src/error.rs) (extension), [`src/lib.rs`](../../../src/lib.rs) (lớp của `/dl`, `/zip`), [`static/app.js`](../../../static/app.js) (`buildCard`, làm mới link), [`templates/home.html`](../../../templates/home.html) (các `<template>`), [`tests/download_test.rs`](../../../tests/download_test.rs), [`tests/ui/specs/result.spec.js`](../../../tests/ui/specs/result.spec.js)

M12 hiển thị kết quả: thumbnail, thời lượng, nút tải, lưới ảnh, nhạc nền, ZIP. Nó cũng xử lý trường hợp **link tải bị lỗi khi người dùng bấm vào**, để điện thoại không mở ra một trang JSON thô. Bài này giải thích:

1. Phần Rust: gắn dữ liệu ẩn vào response (extensions), middleware không cần state, chọn HTML hay JSON theo header.
2. Phần web: `Sec-Fetch-Mode`, `Content-Disposition`, vì sao link tải **không** có thuộc tính `download`, cách làm mới link trước khi hết hạn.

---

## 1. Extensions: "túi" dữ liệu đi kèm response

Middleware cần biết response là lỗi **gì** (hết hạn? sai token?) để viết câu cho người đọc. Body chỉ là JSON đã đóng gói; đọc lại thì vừa tốn vừa vụng. Thay vào đó, `AppError` gắn mã lỗi vào **extensions** của response:

```rust
let mut response = (status, Json(body)).into_response();
response.extensions_mut().insert(self.code);   // không bao giờ được gửi đi
```

- `extensions` là một **type map**: một bảng mà khoá là **kiểu dữ liệu**. Mỗi kiểu chỉ có một giá trị. `insert(ErrorCode::TokenExpired)` cất nó dưới khoá "kiểu `ErrorCode`".
- Lấy ra bằng `response.extensions().get::<ErrorCode>()`, trả `Option<&ErrorCode>`. Cú pháp `::<ErrorCode>` ("turbofish") nói cho Rust biết muốn lấy kiểu nào.
- Extensions chỉ sống trong server, không bao giờ thành header hay body.

```rust
let Some(&code) = response.extensions().get::<ErrorCode>() else {
    return response; // là file, hoặc lỗi không phải của ta
};
```

`Some(&code)` vừa kiểm tra "có giá trị", vừa **sao chép** `ErrorCode` ra khỏi tham chiếu (`&`). Làm được vì `ErrorCode` là `Copy`.

## 2. Middleware không cần state: `from_fn`

M8 dùng `from_fn_with_state` vì middleware cần `AppState`. Middleware này không cần gì, nên dùng `from_fn`:

```rust
pub async fn html_errors_for_browsers(request: Request, next: Next) -> Response {
    let navigation = is_browser_navigation(request.headers());   // đọc TRƯỚC
    let response = next.run(request).await;                      // request bị "tiêu thụ" ở đây
    ...
}
```

Phải đọc header **trước** `next.run(request)`: hàm đó lấy quyền sở hữu `request` (move), dùng xong thì không còn `request` để đọc. Nếu viết ngược thứ tự, compiler báo lỗi "use of moved value".

Thứ tự lớp trong `lib.rs`:

```rust
.route_layer(from_fn_with_state(state.clone(), limits::limit_streams))
.layer(from_fn(routes::pages::html_errors_for_browsers));   // bọc NGOÀI giới hạn
```

Lớp thêm sau thì nằm ngoài. Nhờ vậy lỗi `429` của `limit_streams` cũng được đổi thành trang HTML (test `too_many_downloads_page_keeps_retry_after`).

## 3. `match` trả về tuple

```rust
fn download_error_text(code: ErrorCode) -> (&'static str, &'static str) {
    match code {
        ErrorCode::TokenExpired => ("Link tải đã hết hạn", "Link tải chỉ dùng được trong 60 phút. …"),
        ...
        other => (other.user_message(), "Về trang chủ, dán lại link bài đăng rồi thử lại."),
    }
}
```

Nhánh cuối `other =>` bắt **mọi** mã còn lại và đặt tên cho nó. Câu chữ là `&'static str` (nằm sẵn trong binary), nên không cấp phát bộ nhớ gì.

---

## Kiến thức web

### `Sec-Fetch-Mode`: ai đang hỏi?

Trình duyệt hiện đại tự gắn header `Sec-Fetch-*` vào mọi request, và trang web **không sửa được** chúng:

| Tình huống | `Sec-Fetch-Mode` |
|---|---|
| Người dùng bấm link, mở URL từ lịch sử | `navigate` |
| `fetch()` từ JS của ta | `same-origin` / `cors` |

Server dựa vào đó để chọn **HTML** (cho người đọc) hay **JSON** (cho code). Trình duyệt cũ không gửi header này, nên khi thiếu nó, server xem `Accept` có `text/html` hay không. Đây là một dạng **content negotiation**: cùng một URL, trả nội dung khác nhau theo người hỏi.

### `Content-Disposition: attachment` và thuộc tính `download`

`/dl/…` trả `Content-Disposition: attachment; filename=…` (M4). Header này bảo trình duyệt "lưu file, đừng mở", nên bấm `<a href="/dl/…">` là tải xuống **mà không rời trang**.

Link tải của ta cố ý **không** có thuộc tính `download`:
- Có `download`: trình duyệt luôn coi đây là tải file. Server trả lỗi thì người dùng chỉ thấy "Tải xuống không thành công", không biết vì sao.
- Không có `download`: thành công thì vẫn là tải file (nhờ header trên). Lỗi thì trình duyệt **hiện trang lỗi HTML** ("Link tải đã hết hạn" + nút về trang chủ).

Cách Chrome Android xử lý hai trường hợp này sẽ được kiểm lại trên S24 ở M16.

### Làm mới link trước khi hết hạn

Link tải sống 60 phút (`expires_in`). JS nhớ lúc nhận kết quả. Nếu người dùng bấm tải khi đã quá **55 phút**:
1. Chặn link cũ (`preventDefault`).
2. Gọi lại `/api/resolve` với **đúng văn bản đã dán**. Cache 10 phút của server đã hết, nên đây là một lượt phân tích đầy đủ (vài giây, tốn một lượt rate limit). Nút hiện "Đang làm mới link…", thẻ kết quả mờ đi.
3. Vẽ lại thẻ rồi bấm vào **đúng lựa chọn cũ** trong kết quả mới. Mỗi link có `data-dl="<item>:<format>"` để tìm lại.

Test dùng `page.clock` của Playwright để "tua" đồng hồ trình duyệt 56 phút mà không phải chờ thật.

### Thumbnail: không Referer, không nhảy layout

- `referrerpolicy="no-referrer"` trên `<img>` (thêm vào header `Referrer-Policy` của M10): CDN không thấy trang nào nhúng ảnh.
- Khung ảnh có `aspect-ratio: 3 / 4`, nên chỗ được giữ **trước khi** ảnh tải xong. Trang không nhảy khi ảnh hiện ra (CLS, một chỉ số Lighthouse đo).
- Ảnh lỗi (CDN chặn, link hết hạn) thì JS gỡ `<img>`, để lộ nền gradient của khung: không có biểu tượng ảnh vỡ.

## Thử tay

1. `curl -i localhost:8080/dl/abc` rồi `curl -i -H 'Sec-Fetch-Mode: navigate' localhost:8080/dl/abc`. So sánh `content-type` và nội dung.
2. Trong `html_errors_for_browsers`, chuyển dòng `let navigation = …` xuống dưới `next.run(request).await`. Đọc lỗi compiler.
3. Trong `lib.rs`, đổi thứ tự hai lớp của `downloads` (đặt `html_errors_for_browsers` trước `limit_streams`). Test nào đỏ? Vì sao?
4. Chạy `npx playwright test specs/result.spec.js --project=desktop --headed` (cần màn hình) để xem trình duyệt tự bấm.

## Tự kiểm tra

- Vì sao không đọc lại body JSON để biết mã lỗi?
- Một trang khác (của kẻ xấu) có giả `Sec-Fetch-Mode: navigate` trong `fetch()` được không? Nếu được thì có hại gì không?
- Tại sao làm mới link ở phút 55 chứ không đợi tới phút 60?
- Nếu bỏ `aspect-ratio` trên `.thumb`, Lighthouse sẽ trừ điểm ở chỉ số nào?
