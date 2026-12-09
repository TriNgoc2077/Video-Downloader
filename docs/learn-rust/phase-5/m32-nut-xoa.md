# M32 — Nút xoá ô nhập

File liên quan: [`templates/_tool.html`](../../../templates/_tool.html) (nút), [`static/app.css`](../../../static/app.css) (`.clear-btn`), [`static/app.js`](../../../static/app.js) (`syncClear`, xử lý bấm), [`tests/ui/specs/resolve.spec.js`](../../../tests/ui/specs/resolve.spec.js) (3 test `clear …`). Kế hoạch: [phase-5-plan.md §5.3](../../phases/phase-5-plan.md), quyết định D35.

Milestone này không có Rust. Phần đáng ghi lại là cách **huỷ một việc đang chạy** và cách **giữ trạng thái đúng** khi người dùng bấm xoá giữa chừng.

## 1. Nút chỉ hiện khi có gì để xoá

```js
const syncClear = () => {
  clearBtn.hidden = input.value === '';
};
input.addEventListener('input', syncClear);
```

Sự kiện `input` chạy khi người dùng gõ, dán hoặc xoá. Nó **không** chạy khi code tự gán `input.value = …`. Vì vậy những chỗ tự gán (nút Dán, sau khi xoá) phải gọi `syncClear()` bằng tay. Lúc trang vừa mở cũng gọi một lần, vì `/share` có thể đã điền sẵn link vào ô.

Trong HTML, nút có sẵn `hidden`. CSS có `.clear-btn[hidden] { display: none; }`, vì `.clear-btn { display: grid }` sẽ đè lên kiểu mặc định của thuộc tính `hidden` (`hidden` chỉ là `display: none` trong stylesheet của trình duyệt, nên bị luật của mình thắng).

## 2. Huỷ lượt phân tích đang chạy

`resolve()` đã dùng `AbortController` từ M11: mỗi lượt có một `controller`, biến `inflight` trỏ tới lượt mới nhất. Khi kết quả về, code kiểm `if (controller !== inflight) return false;`, tức là lượt này đã bị thay thì bỏ qua.

Nút xoá tận dụng đúng quy tắc đó:

```js
const stale = inflight;
inflight = null;   // từ giờ kết quả của lượt cũ bị bỏ qua
stale.abort();     // fetch dừng, nhánh catch thấy controller !== inflight → im lặng
setBusy(false);    // bỏ khung chờ (skeleton), nút "Lấy video" về như cũ
```

Vì sao cần cả hai dòng đầu? `abort()` chỉ có tác dụng khi `fetch` hoặc `res.json()` còn đang chạy. Lúc đó nhánh `catch` nhận `AbortError` và vốn đã bỏ qua lỗi này, không hiện gì. Nhưng nếu câu trả lời **đã về xong** thì `abort()` không còn tác dụng. Khi ấy chỉ còn phép so `controller !== inflight` chặn được kết quả cũ, nên phải đặt `inflight = null` trước.

## 3. Đếm ngược sau 429 vẫn giữ

Sau lỗi `RATE_LIMITED`, nút "Lấy video" bị khoá tới khi đếm xong. Nút xoá **không** đụng vào `countdown`. `setBusy(false)` đặt `goBtn.disabled = busy || countdown > 0`, nên nút vẫn khoá. Test `clear button keeps the 429 countdown` giữ điều này.

## Thử tay

1. Bỏ dòng `stale.abort();` rồi chạy `npx playwright test -g "cancels"` (trong `tests/ui`). Test vẫn pass, vì `inflight = null` đã đủ để bỏ qua kết quả về muộn. `abort()` chỉ giúp không tải thêm dữ liệu vô ích.
2. Bỏ luật `.clear-btn[hidden]` trong CSS rồi chạy test đầu tiên: nút sẽ luôn hiện.
