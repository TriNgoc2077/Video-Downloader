# M29 — Cập nhật yt-dlp bằng Dependabot

File liên quan: [`requirements.txt`](../../../requirements.txt), [`.github/dependabot.yml`](../../../.github/dependabot.yml), [`.github/workflows/tools-check.yml`](../../../.github/workflows/tools-check.yml), [`src/readiness.rs`](../../../src/readiness.rs). Sổ tay dùng hằng ngày: [deploy-render.md §5](../../ops/deploy-render.md).

## 1. Vì sao phải cập nhật yt-dlp thường xuyên

yt-dlp không gọi "API chính thức" nào. Nó đọc trang web của IG / FB / TikTok rồi tìm link video trong đó. Khi các nền tảng đổi giao diện hay cách chống bot, yt-dlp cũ sẽ hỏng và nhóm phát triển ra bản sửa, thường vài lần mỗi tháng. Vì vậy **phần dễ hỏng nhất của PasteGo không nằm trong code của mình** mà là phiên bản yt-dlp.

Tại sao vẫn **ghim** phiên bản (`yt-dlp[default]==2026.10.26`) mà không luôn lấy bản mới nhất:
- **Tái tạo được:** build hôm nay và build tuần sau ra cùng một image. Khi có lỗi, biết chắc bản nào đang chạy.
- **Quay lại được:** bản mới làm hỏng thì trở về commit trước là có lại bản cũ.
- Cái giá của việc ghim là phải có người nâng phiên bản. Dependabot làm việc đó thay mình.

Giống JS: `requirements.txt` + `==` tương đương `package.json` ghi phiên bản cố định. `pip` thuần không có file lock như `package-lock.json` (các công cụ khác như uv, poetry, pip-tools thì có), nên ở đây ghim thẳng bằng `==`.

## 2. Dependabot là gì

Đây là một con bot có sẵn trong GitHub, miễn phí và không cần cài gì. Bạn chỉ cần thêm file `.github/dependabot.yml` vào repo. Theo lịch đặt trong file, GitHub sẽ:
1. Đọc file phụ thuộc (ở đây là `requirements.txt`, hệ `pip`).
2. Hỏi kho gói (PyPI) xem có bản mới hơn không.
3. Nếu có: tạo nhánh `dependabot/pip/…`, sửa số phiên bản, rồi mở **Pull Request**. PR kèm release notes và danh sách commit của gói.

Từng phần trong file của mình:

```yaml
- package-ecosystem: "pip"     # loại file phụ thuộc
  directory: "/"               # file nằm ở gốc repo
  schedule:
    interval: "daily"          # "daily" = thứ Hai → thứ Sáu
    time: "07:00"
    timezone: "Asia/Ho_Chi_Minh"
  allow:                       # chỉ theo dõi 2 gói này
    - dependency-name: "yt-dlp"
    - dependency-name: "gallery-dl"
  groups:                      # gộp 2 gói vào 1 PR
    extract-tools:
      patterns: ["yt-dlp", "gallery-dl"]
  commit-message:
    prefix: "chore(tools)"     # tiêu đề PR: "chore(tools): bump …"
```

- **Vì sao đổi tên file:** Dependabot cho Python tìm các file phụ thuộc theo tên quen thuộc (`requirements.txt`, `requirements.in`, `pyproject.toml`…). Với tên lạ như `tools-versions.txt` thì không chắc nó nhận ra, nên đặt tên chuẩn cho chắc.
- **Vì sao có `allow`:** không có dòng này thì Dependabot theo dõi mọi gói trong file, gồm cả `curl_cffi` (thư viện giả dấu vân tay trình duyệt). Gói này nâng bừa dễ làm hỏng việc tải, nên mình để bạn tự nâng.
- **Vì sao có `groups`:** không gộp thì mỗi gói một PR. Hai gói hay ra bản cùng tuần thì sẽ phải merge hai lần, và mỗi lần Render build lại một lần.
- **Giữ nguyên `[default]`:** `yt-dlp[default]` là gói "kèm phần phụ" (extra), cài thêm các thư viện tuỳ chọn yt-dlp nên có. Dependabot chỉ sửa số sau `==`.

## 3. GitHub Actions chạy kiểm tra trên PR

Dependabot chỉ sửa số phiên bản, nó không biết bản mới có cài và chạy được không. Việc kiểm tra do **GitHub Actions** đảm nhận: máy ảo của GitHub chạy các lệnh trong `.github/workflows/*.yml` mỗi khi có sự kiện.

```yaml
on:
  pull_request:                # chạy khi có PR…
    paths:                     # …nhưng chỉ khi PR sửa một trong các file này
      - "requirements.txt"
      - "Dockerfile"
  workflow_dispatch:           # có nút "Run workflow" để chạy tay

permissions:
  contents: read               # chỉ được đọc repo, không ghi
```

Các bước trong job `image`:
1. `actions/checkout`: tải mã nguồn của PR về máy ảo.
2. `docker build`: build **đúng Dockerfile Render dùng**. Nếu `pip install` hỏng, chẳng hạn bản mới cần Python mới hơn, thì PR hiện ❌ ở bước này.
3. Chạy `yt-dlp --version`, `gallery-dl --version` và `ffmpeg -version` **bên trong image**.
4. Chạy server trong container rồi gọi `/readyz` tối đa 30 lần, mỗi lần cách nhau 1 giây. Server báo `ready` thì ✅. Đây chính là câu hỏi "Render deploy xong có chạy không?", hỏi trước khi merge.

**Workflow không làm:** tải thử video thật. IP của GitHub là IP datacenter của Microsoft, IG / FB hay đòi đăng nhập với các IP này. Test sẽ đỏ vì lý do không liên quan tới bản yt-dlp mới, và một test hay đỏ vô cớ thì chẳng ai tin nữa ("flaky test"). Tải thật thì bạn làm sau khi merge (bước 4 trong sổ tay).

**Bảo mật của workflow chạy trên PR của Dependabot:** GitHub cho PR do Dependabot mở một token **chỉ đọc**, và không đưa secret của repo vào workflow. Workflow của mình cũng không cần secret nào: `TOKEN_KEY` để chạy thử được sinh ngẫu nhiên ngay trong bước đó (`openssl rand`).

## 4. Từ lúc merge tới lúc chạy trên Render

```
Dependabot mở PR → tools-check ✅ → bạn bấm Merge
   → commit mới trên master → Render thấy commit (autoDeploy)
   → build Dockerfile (pip install bản mới) → health check /healthz
   → chuyển traffic sang container mới → container cũ tắt
```

Chuỗi này gọi là **CD (Continuous Deployment)**: mỗi commit lên nhánh chính là một lần deploy. Mình đã có nó từ M23 nhờ Render. M29 chỉ thêm một "cổng duyệt" ở trước, chính là PR.

So với cách (A) ta đã bỏ qua, tức Action tự commit thẳng `master`: dòng chảy giống hệt, chỉ thiếu bước người duyệt. Muốn chuyển sang tự động hoàn toàn về sau thì có thể bật **auto-merge** cho PR của Dependabot khi `tools-check` xanh.

## 5. Biết server đang chạy bản nào (phần Rust)

Trước M29, `src/readiness.rs` chạy `yt-dlp --version` mỗi phút nhưng **bỏ đi** kết quả (`Stdio::null()`), chỉ xem lệnh thành công hay không. Giờ:

```rust
let child = Command::new(&tool.program)
    .arg(tool.version_arg)
    .stdout(Stdio::piped())   // giữ stdout lại thay vì bỏ
    .output();                // chờ chạy xong, trả về status + stdout
```

- `.status()` → chỉ có mã thoát. `.output()` → có thêm `stdout: Vec<u8>` (bytes thô, chưa chắc là UTF-8).
- `String::from_utf8_lossy(&bytes)`: bytes → chữ. Byte nào không hợp lệ thì thay bằng `�` chứ không lỗi. Kết quả là `Cow<str>`, đã gặp ở M14: không copy nếu bytes vốn hợp lệ.
- `first_line` là **hàm thuần** (không chạy tiến trình, không I/O), nên test được bằng unit test ngay trong file (`#[cfg(test)] mod tests`).
- `.chars().take(100)` cắt theo **ký tự**, không theo byte. Cắt `&s[..100]` có thể rơi vào giữa một chữ có dấu và gây panic (xem M2, `is_char_boundary`). Test `first_line_is_capped` dùng `"é"` (2 byte) để bắt đúng lỗi đó.
- Chỉ log khi trạng thái **đổi sang `Ok`** (`was_ok` là trạng thái lần kiểm trước). Lần kiểm mỗi phút sau đó không log lại, để log không bị rác.
- `if let Some(x) = … && !was_ok` là **let-chain** (Rust 2024), đã gặp ở M3.

Trên Render → Logs sẽ thấy:
```json
{"message":"tool ready","tool":"yt-dlp","version":"2026.10.26"}
```

## 6. Cách tự làm lại (cho dự án khác)

1. Ghim phụ thuộc vào file mà Dependabot hiểu (`requirements.txt`, `package.json`, `Cargo.toml`, `Dockerfile`, …).
2. Thêm `.github/dependabot.yml`, mỗi hệ một khối `- package-ecosystem: …`.
3. Thêm workflow chạy trên `pull_request`, kiểm đúng thứ mà bản nâng có thể làm hỏng (build, chạy thử).
4. Đảm bảo merge là deploy (Render autoDeploy, hoặc một workflow deploy chạy trên `push` vào `master`).
5. Có đường quay lại (rollback trên host + `git revert`).

## Thử tay

1. Trên GitHub: **Insights → Dependency graph → Dependabot**. Dòng `requirements.txt` hiện lần kiểm gần nhất. Bấm **Check for updates** để chạy ngay, không cần chờ lịch.
2. Tab **Actions → tools-check → Run workflow** (chạy tay trên `master`). Xem từng bước, mở log bước "Server starts and reports ready" để thấy dòng `tool ready`.
3. Ở local: `cargo test --lib readiness`. Sửa `MAX_VERSION_CHARS` thành `5` rồi xem test nào đỏ và vì sao.
4. Thử đổi `--version` của yt-dlp thành `--versionx` trong `src/readiness.rs`, chạy `cargo run`, gọi `curl localhost:8080/readyz` để thấy `"yt-dlp":"failed"` và dòng `WARN` trong log. Nhớ sửa lại.
