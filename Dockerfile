# PasteGo container image: Rust binary + yt-dlp / gallery-dl (pinned in
# requirements.txt) + ffmpeg. HTML templates, CSS and JS are compiled into
# the binary, so nothing else from the repo is copied into the final image.
#
#   docker build -t pastego .
#   docker run --rm -p 8080:10000 -e TOKEN_KEY="$(openssl rand -base64 32)" pastego

# ---- 1. Build the binary -------------------------------------------------
FROM rust:1.97-slim-bookworm AS build
WORKDIR /src

# Dependencies first: this layer is reused as long as Cargo.toml/Cargo.lock
# do not change (a dummy lib + main stands in for the real sources).
COPY Cargo.toml Cargo.lock ./
RUN mkdir src \
 && echo 'fn main() {}' > src/main.rs \
 && touch src/lib.rs \
 && cargo build --release --locked \
 && rm -rf src

COPY src ./src
COPY templates ./templates
COPY static ./static
# touch: make cargo rebuild our crate instead of reusing the dummy one.
RUN touch src/main.rs src/lib.rs \
 && cargo build --release --locked

# ---- 2. Runtime image ----------------------------------------------------
FROM debian:bookworm-slim

RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates ffmpeg python3 python3-venv \
 && rm -rf /var/lib/apt/lists/*

# yt-dlp + gallery-dl in their own venv, same versions as development.
COPY requirements.txt /tmp/requirements.txt
RUN python3 -m venv /opt/tools \
 && /opt/tools/bin/pip install --no-cache-dir -r /tmp/requirements.txt \
 && rm /tmp/requirements.txt

# Deno: yt-dlp runs YouTube's JavaScript challenge with it (M30). Without
# it YouTube still answers, but throttles downloads to ~450 KB/s.
COPY --from=denoland/deno:bin-2.9.8 /deno /usr/local/bin/deno

COPY --from=build /src/target/release/pastego /usr/local/bin/pastego

# Not root. The app writes no files (media is streamed, logs go to stdout).
RUN useradd --system --no-create-home pastego
USER pastego

# Render sends traffic to port 10000 by default.
ENV BIND_ADDR=0.0.0.0:10000 \
    YTDLP_PATH=/opt/tools/bin/yt-dlp \
    GALLERYDL_PATH=/opt/tools/bin/gallery-dl \
    FFMPEG_PATH=/usr/bin/ffmpeg \
    DENO_DIR=/tmp/deno \
    LOG_FORMAT=json \
    RUST_LOG=info
EXPOSE 10000

CMD ["pastego"]
