#!/usr/bin/env bash
# Render the PWA icons and the link-preview image (static/og/og-default.png)
# from the SVG sources. The PNGs are committed, so
# building the server never needs these tools.
#
# Needs: Chrome/Chromium (renders the SVG exactly as browsers do; ImageMagick's
# own SVG renderer drops gradients and strokes) and ImageMagick 7 (`magick`).
#
#   scripts/make-icons.sh
set -euo pipefail
cd "$(dirname "$0")/../static/icons"

CHROME=$(command -v google-chrome || command -v chromium || command -v chromium-browser) \
  || { echo "Chrome/Chromium not found" >&2; exit 1; }
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

render() { # <svg> <size> <out.png> [flatten-colour]
  # Draw large (1024 px), then scale down: smooth edges at every size.
  "$CHROME" --headless=new --disable-gpu --hide-scrollbars \
    --default-background-color=00000000 --window-size=1024,1024 \
    --screenshot="$tmp/big.png" "file://$PWD/$1" >/dev/null 2>&1
  if [ -n "${4:-}" ]; then
    magick "$tmp/big.png" -background "$4" -flatten -resize "$2x$2" -strip "$3"
  else
    magick "$tmp/big.png" -resize "$2x$2" -strip "PNG32:$3"
  fi
}

render icon.svg 192 icon-192.png
render icon.svg 512 icon-512.png
render maskable.svg 512 maskable-512.png
# iOS shows transparency as black: full-bleed version, flattened.
render maskable.svg 180 apple-touch-180.png "#6a2bf0"

ls -l ./*.png

# Link preview, 1200×630: drawn at 2× then scaled down. Its text needs the
# Noto Sans fonts (Vietnamese marks); look at the PNG after rendering.
cd ../og
"$CHROME" --headless=new --disable-gpu --hide-scrollbars --force-device-scale-factor=2 \
  --window-size=1200,630 --screenshot="$tmp/og.png" "file://$PWD/og.svg" >/dev/null 2>&1
magick "$tmp/og.png" -resize 1200x630 -strip -quality 95 PNG24:og-default.png
ls -l og-default.png
