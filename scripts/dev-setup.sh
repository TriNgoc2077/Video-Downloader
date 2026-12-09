#!/usr/bin/env bash
# Install the pinned extraction tools (yt-dlp, gallery-dl) into ./.venv
# and create a local .env from .env.example if there is none yet.
#
# Usage: scripts/dev-setup.sh
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

if command -v uv >/dev/null 2>&1; then
  [ -d .venv ] || uv venv -q .venv
  uv pip install -q --python .venv/bin/python -r requirements.txt
else
  [ -d .venv ] || python3 -m venv .venv
  .venv/bin/pip install -q -r requirements.txt
fi

if ! command -v ffmpeg >/dev/null 2>&1; then
  echo "WARNING: ffmpeg not found on PATH (needed for HD downloads). Install it, e.g. 'sudo apt install ffmpeg'." >&2
fi

if ! command -v deno >/dev/null 2>&1; then
  echo "NOTE: deno not found on PATH. YouTube still works but is throttled (see https://deno.com)." >&2
fi

if [ ! -f .env ]; then
  cp .env.example .env
  echo "Created .env from .env.example"
fi

echo "yt-dlp     $(.venv/bin/yt-dlp --version)"
echo "gallery-dl $(.venv/bin/gallery-dl --version)"
echo "ffmpeg     $(ffmpeg -version 2>/dev/null | head -1 | cut -d' ' -f3 || echo missing)"
echo "Done. Start the server with: cargo run"
