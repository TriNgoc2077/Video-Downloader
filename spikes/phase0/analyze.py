"""Phase 0 spike: analyse yt-dlp / gallery-dl JSON and probe CDN behaviour.

For every media URL found, sends a small Range request (bytes=0-1023) in three modes:
  bare      - no headers at all (what a browser on another origin roughly gets)
  headers   - http_headers from the extractor
  full      - http_headers + cookies from the extractor
and records status, content-type, content-disposition, CORP and the URL expiry hint.

Usage: python -I analyze.py [--label local]   -> prints a report, writes out/<label>/report.json
"""
import argparse
import json
import pathlib
import re
import time
import urllib.error
import urllib.parse
import urllib.request

HERE = pathlib.Path(__file__).parent
UA = "Mozilla/5.0 (Linux; Android 14) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130 Mobile Safari/537.36"


def probe(url, headers=None, cookies=None):
    h = {"Range": "bytes=0-1023"}
    if headers:
        h.update(headers)
    else:
        h["User-Agent"] = UA  # urllib's default UA is blocked everywhere; keep a browser UA
    if cookies:
        h["Cookie"] = cookies
    req = urllib.request.Request(url, headers=h)
    t0 = time.monotonic()
    try:
        with urllib.request.urlopen(req, timeout=15) as r:
            r.read(1024)
            hd = r.headers
            status = r.status
    except urllib.error.HTTPError as e:
        hd, status = e.headers, e.code
    except Exception as e:  # noqa: BLE001
        return {"status": f"ERR {type(e).__name__}"}
    return {
        "status": status,
        "ms": int((time.monotonic() - t0) * 1000),
        "type": hd.get("Content-Type"),
        "range": hd.get("Content-Range"),
        "disp": hd.get("Content-Disposition"),
        "corp": hd.get("Cross-Origin-Resource-Policy"),
        "acao": hd.get("Access-Control-Allow-Origin"),
    }


def expiry_hint(url):
    q = urllib.parse.parse_qs(urllib.parse.urlparse(url).query)
    for k in ("oe", "x-expires", "expire", "expires"):
        if k in q:
            v = q[k][0]
            try:
                ts = int(v, 16) if k == "oe" else int(v)
                return f"{k}=+{(ts - time.time()) / 3600:.1f}h"
            except ValueError:
                return f"{k}={v}"
    m = re.search(r"/([0-9a-f]{8})/video/", url)  # tiktok v77 style path expiry (hex ts)
    if m:
        return f"path=+{(int(m.group(1), 16) - time.time()) / 3600:.1f}h"
    return "-"


def cookie_str(fmt):
    c = fmt.get("cookies")
    if not c:
        return None
    # yt-dlp serialises as 'name=value; Domain=...; Path=...; ...' – keep only name=value pairs
    # Values may be quoted (tt_chain_token="...") – the CDN rejects the quoted form, so strip quotes.
    keep = []
    for p in (x.strip() for x in c.split(";")):
        if "=" not in p:
            continue
        k, v = p.split("=", 1)
        if k.lower() not in ("domain", "path", "expires", "max-age", "secure", "httponly", "samesite"):
            keep.append(f"{k}={v.strip(chr(34))}")
    return "; ".join(keep) or None


def video_rows(sid, d):
    entries = d.get("entries") or [d]
    for e in entries:
        if e is None:
            continue
        fmts = e.get("formats") or []
        # null codec = unknown (IG "1/2/3", FB "sd/hd" are muxed h264+aac); only "none" means absent.
        # TikTok "download" is the watermarked version -> excluded.
        prog = [f for f in fmts if f.get("vcodec") != "none" and f.get("acodec") != "none"
                and f.get("format_id") != "download"]
        vonly = [f for f in fmts if f.get("vcodec") != "none" and f.get("acodec") == "none"]
        aonly = [f for f in fmts if f.get("vcodec") == "none" and f.get("acodec") != "none"]
        summary = {
            "sid": sid, "entry": e.get("id"), "extractor": e.get("extractor"),
            "duration": e.get("duration"), "n_formats": len(fmts),
            "progressive": [(f.get("format_id"), f.get("ext"), f.get("height"), f.get("vcodec"), f.get("protocol"),
                             f.get("filesize") or f.get("filesize_approx")) for f in prog],
            "video_only": len(vonly), "audio_only": len(aonly),
            "header_keys": sorted((e.get("http_headers") or {}).keys()),
        }
        best = max(prog, key=lambda f: (f.get("height") or 0, f.get("tbr") or 0), default=None)
        if best:
            u = best["url"]
            summary["best"] = best.get("format_id")
            summary["expiry"] = expiry_hint(u)
            summary["host"] = urllib.parse.urlparse(u).hostname
            summary["has_cookies"] = bool(best.get("cookies"))
            summary["probe_bare"] = probe(u)
            summary["probe_headers"] = probe(u, best.get("http_headers"))
            summary["probe_full"] = probe(u, best.get("http_headers"), cookie_str(best))
        thumbs = e.get("thumbnails") or []
        if thumbs:
            t = thumbs[-1]["url"]
            summary["thumb_host"] = urllib.parse.urlparse(t).hostname
            summary["thumb_probe"] = probe(t)
        yield summary


def image_rows(sid, msgs):
    urls = [m for m in msgs if m[0] == 3]
    out = {"sid": sid, "source": "gallery-dl", "n_files": len(urls),
           "exts": sorted({m[2].get("extension") for m in urls})}
    if urls:
        u = urls[0][1]
        out["host"] = urllib.parse.urlparse(u).hostname
        out["expiry"] = expiry_hint(u)
        out["probe_bare"] = probe(u)
    return out


def ig_image_rows(sid, d):
    entries = d.get("entries") or [d]
    out = {"sid": sid, "source": "yt-dlp --ignore-no-formats-error", "n_files": len(entries)}
    u = entries[0]["thumbnails"][-1]["url"]
    out["host"] = urllib.parse.urlparse(u).hostname
    out["expiry"] = expiry_hint(u)
    out["probe_bare"] = probe(u)
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--label", default="local")
    args = ap.parse_args()
    out = HERE / "out" / args.label
    report = []
    for f in sorted(out.glob("*.json")):
        if f.name in ("runs.json", "report.json"):
            continue
        sid = f.name.split(".")[0]
        d = json.loads(f.read_text())
        if d is None:
            continue
        if f.name.endswith(".gdl.json"):
            report.append(image_rows(sid, d))
        elif f.name.endswith(".img.json"):
            report.append(ig_image_rows(sid, d))
        else:
            report.extend(video_rows(sid, d))
    for r in report:
        print(json.dumps(r, ensure_ascii=False))
    (out / "report.json").write_text(json.dumps(report, indent=2, ensure_ascii=False))


if __name__ == "__main__":
    main()
