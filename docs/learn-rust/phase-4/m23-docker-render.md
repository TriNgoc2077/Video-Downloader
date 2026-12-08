# M23 (rút gọn) — Docker image cho Render

## Multi-stage build
`Dockerfile` có 2 tầng:
1. `rust:1.97-slim-bookworm` (`AS build`): có cargo + trình biên dịch → build `target/release/pastego`.
2. `debian:bookworm-slim`: chỉ chép **binary** sang, cộng ffmpeg + Python venv (yt-dlp, gallery-dl).

Image cuối không chứa Rust toolchain (vài GB) hay mã nguồn. Giống JS: build bằng Node, deploy chỉ thư mục `dist/`.

## Cache dependency (mẹo của Rust)
Docker cache theo từng lệnh: nếu file `COPY` vào không đổi thì dùng lại kết quả cũ.
```dockerfile
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo 'fn main() {}' > src/main.rs && touch src/lib.rs \
 && cargo build --release --locked && rm -rf src
```
- Bước này chỉ build **các crate phụ thuộc** (axum, tokio…). Lâu nhất, nhưng chỉ chạy lại khi `Cargo.toml` / `Cargo.lock` đổi.
- Sau đó `COPY src` + `touch` + build lần 2: chỉ biên dịch crate `pastego` (~20 s).
- `touch`: thời gian sửa file thật có thể **cũ hơn** file giả vừa build, cargo sẽ tưởng không có gì đổi. `touch` ép cargo build lại.
- `--locked`: bắt buộc dùng đúng phiên bản trong `Cargo.lock` (như `npm ci`).

## Vì sao chỉ cần binary
- askama biên dịch template HTML **vào trong binary** lúc build (macro), không đọc file lúc chạy.
- CSS/JS cũng được gói vào binary (D19). Nên tầng 2 không cần `templates/` hay `static/`.

## Cấu hình qua biến môi trường
App đã đọc `BIND_ADDR`, `YTDLP_PATH`… (`src/config.rs`), nên Dockerfile chỉ đặt `ENV`. Không sửa dòng Rust nào để chạy trên Render (cổng mặc định 10000).
