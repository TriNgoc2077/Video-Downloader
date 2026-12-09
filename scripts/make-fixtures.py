#!/usr/bin/env python3
"""Turn Phase 0 raw extractor output into small, safe test fixtures.

    python3 -I scripts/make-fixtures.py [spikes/phase0/out/verify]

Raw output (gitignored) contains signed CDN URLs and live TikTok cookies. This
script writes tests/fixtures/*.json with:
  - CDN URLs replaced by fake ones (same scheme + host + file extension; equal
    real URLs map to equal fake URLs, so de-duplication can still be tested),
  - cookie values replaced (Set-Cookie layout and quotes kept),
  - names / titles / descriptions replaced by neutral text,
  - only the keys the Rust code reads.
"""

import json
import re
import sys
from pathlib import Path
from urllib.parse import urlsplit

ROOT = Path(__file__).resolve().parent.parent
SRC = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "spikes/phase0/out/verify"
OUT = ROOT / "tests/fixtures"

# Public page URLs are kept; everything else (CDN) is replaced.
PAGE_HOSTS = {"www.tiktok.com", "www.instagram.com", "instagram.com",
              "www.facebook.com", "m.facebook.com", "facebook.com", "www.youtube.com"}
KNOWN_EXT = {".jpg", ".jpeg", ".png", ".webp", ".mp4", ".m4a", ".mp3", ".image"}
COOKIE_ATTRS = {"domain", "path", "expires", "max-age", "samesite", "secure", "httponly"}

YTDLP_INFO_KEYS = {"_type", "id", "title", "description", "uploader", "channel", "duration",
                   "thumbnail", "thumbnails", "formats", "entries", "http_headers", "cookies",
                   "webpage_url", "extractor_key"}
YTDLP_FORMAT_KEYS = {"format_id", "ext", "vcodec", "acodec", "width", "height", "filesize",
                     "filesize_approx", "tbr", "protocol", "format_note", "url", "http_headers",
                     "cookies", "container", "language", "language_preference"}
THUMB_KEYS = {"url", "width", "height", "id"}
GDL_KEYS = {"category", "subcategory", "id", "num", "extension", "type", "width", "height",
            "duration", "user", "username", "title", "desc", "post_text", "caption"}

TEXT = {  # neutral replacements; one non-ASCII sample kept for filename tests (M4)
    "title": "Sample title", "description": "Sample description", "uploader": "Sample Author",
    "channel": "sample_channel", "user": "sample_user", "username": "Sample User",
    "desc": "Ảnh mẫu tiếng Việt 🌸 #test", "post_text": "Sample post text",
    "caption": "Sample caption",
}

url_map: dict[str, str] = {}


def fake_url(url: str) -> str:
    parts = urlsplit(url)
    if parts.hostname in PAGE_HOSTS:
        return url
    if url not in url_map:
        m = re.search(r"(\.[A-Za-z0-9]{2,5})$", parts.path)
        ext = m.group(1).lower() if m and m.group(1).lower() in KNOWN_EXT else ""
        url_map[url] = f"{parts.scheme}://{parts.hostname}/fake/{len(url_map) + 1}{ext}"
    return url_map[url]


def fake_cookies(raw: str) -> str:
    out = []
    for token in raw.split("; "):
        name, sep, value = token.partition("=")
        if sep and name.strip().lower() not in COOKIE_ATTRS:
            fake = f"fake-{name.strip()}"
            value = f'"{fake}"' if value.startswith('"') else fake
        out.append(f"{name}{sep}{value}")
    return "; ".join(out)


def clean_headers(headers):
    if not isinstance(headers, dict):
        return headers
    return {k: (fake_cookies(v) if k.lower() == "cookie" else v) for k, v in headers.items()}


def clean_text(key, value):
    if key in TEXT and isinstance(value, str) and value:
        return TEXT[key]
    return value


def clean_ytdlp(info: dict) -> dict:
    out = {}
    for key, value in info.items():
        if key not in YTDLP_INFO_KEYS:
            continue
        if key == "formats":
            value = [clean_format(f) for f in value]
        elif key == "entries":
            value = [clean_ytdlp(e) for e in value]
        elif key == "thumbnails":
            value = [{k: (fake_url(v) if k == "url" else v) for k, v in t.items() if k in THUMB_KEYS}
                     for t in value]
        elif key == "thumbnail":
            value = fake_url(value)
        elif key == "cookies":
            value = fake_cookies(value)
        elif key == "http_headers":
            value = clean_headers(value)
        else:
            value = clean_text(key, value)
        out[key] = value
    return out


def clean_format(fmt: dict) -> dict:
    out = {}
    for key, value in fmt.items():
        if key not in YTDLP_FORMAT_KEYS:
            continue
        if key == "url":
            value = fake_url(value)
        elif key == "cookies":
            value = fake_cookies(value)
        elif key == "http_headers":
            value = clean_headers(value)
        out[key] = value
    return out


def clean_gdl_kw(kw: dict) -> dict:
    return {k: clean_text(k, v) for k, v in kw.items() if k in GDL_KEYS}


def clean_gdl(messages: list) -> list:
    out = []
    for msg in messages:
        if msg[0] == 2:
            out.append([2, clean_gdl_kw(msg[1])])
        elif msg[0] == 3:
            out.append([3, fake_url(msg[1]), clean_gdl_kw(msg[2])])
        else:
            out.append(msg)
    return out


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    jobs = [("tt_video.json", "tt_video.ytdlp.json", clean_ytdlp),
            ("ig_reel.json", "ig_reel.ytdlp.json", clean_ytdlp),
            ("fb_reel.json", "fb_reel.ytdlp.json", clean_ytdlp),
            ("ig_post.img.json", "ig_post.ytdlp.json", clean_ytdlp),
            ("tt_photo.gdl.json", "tt_photo.gdl.json", clean_gdl),
            ("fb_post.gdl.json", "fb_post.gdl.json", clean_gdl),
            # M30: youtube.com/shorts/iUhKSn4tEgk (2026-12-09), original + AI-dubbed audio
            ("yt_short.json", "yt_short.ytdlp.json", clean_ytdlp)]
    for src, dst, clean in jobs:
        url_map.clear()
        data = clean(json.loads((SRC / src).read_text()))
        (OUT / dst).write_text(json.dumps(data, ensure_ascii=False, indent=1) + "\n")
        print(f"{dst}: {(OUT / dst).stat().st_size} bytes, {len(url_map)} fake URLs")


if __name__ == "__main__":
    main()
