"""Phase 0 spike: run yt-dlp -J on each sample and save raw JSON + stderr + timing.

Usage: python extract.py [--label local] [--ies instagram,facebook,tiktok]
Outputs to out/<label>/<id>.json|.err and out/<label>/runs.json
"""
import argparse
import json
import pathlib
import subprocess
import time
import urllib.parse
import urllib.request

HERE = pathlib.Path(__file__).parent
YTDLP = str(HERE / ".venv" / "bin" / "yt-dlp")
GALLERYDL = str(HERE / ".venv" / "bin" / "gallery-dl")
# Restrict to the platform extractors only (no generic extractor -> no SSRF).
DEFAULT_IES = "Instagram,instagram:story,facebook,facebook:reel,FacebookRedirectURL,TikTok,vm.tiktok"


SHORT_HOSTS = {"vt.tiktok.com", "vm.tiktok.com", "fb.watch"}


def expand(url):
    """Follow redirects of share/short links (vt.tiktok.com/...), drop the query string."""
    u = urllib.parse.urlparse(url)
    if u.hostname not in SHORT_HOSTS and not u.path.startswith("/share/"):
        return url
    req = urllib.request.Request(url, method="HEAD", headers={"User-Agent": "Mozilla/5.0"})
    with urllib.request.urlopen(req, timeout=10) as r:
        final = urllib.parse.urlparse(r.geturl())
    return final._replace(query="", fragment="").geturl()


def load_samples():
    for line in (HERE / "samples.txt").read_text().splitlines():
        if not line.strip() or line.startswith("#"):
            continue
        sid, platform, kind, url = (p.strip() for p in line.split("|"))
        yield {"id": sid, "platform": platform, "kind": kind, "input_url": url, "url": expand(url)}


def fallbacks(s, ies):
    """Image-post fallbacks found in Phase 0: IG via yt-dlp thumbnails, TikTok/FB via gallery-dl."""
    if s["platform"] == "instagram":
        yield "yt-dlp-img", "img", [YTDLP, "--ignore-config", "--no-cache-dir", "-J", "--no-warnings",
                                     "--ignore-no-formats-error", "--use-extractors", ies, "--", s["url"]]
    else:
        yield "gallery-dl", "gdl", [GALLERYDL, "--config-ignore", "-j", s["url"]]


def run_fallback(s, tool, suffix, cmd, out):
    t0 = time.monotonic()
    try:
        p = subprocess.run(cmd, capture_output=True, text=True, timeout=90)
        code, stdout, stderr = p.returncode, p.stdout, p.stderr
    except subprocess.TimeoutExpired:
        code, stdout, stderr = -1, "", "TIMEOUT"
    dt = round(time.monotonic() - t0, 2)
    (out / f"{s['id']}.{suffix}.err").write_text(stderr)
    if code == 0 and stdout.strip():
        (out / f"{s['id']}.{suffix}.json").write_text(stdout)
    tail = (stderr.strip().splitlines() or [""])[-1][:150]
    print(f"{'':9} {tool:11} exit={code:<3} {dt:>6}s  {tail}")
    return {**s, "tool": tool, "exit": code, "secs": dt, "stderr_tail": [tail]}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--label", default="local")
    ap.add_argument("--ies", default=DEFAULT_IES)
    ap.add_argument("--only", default="")
    args = ap.parse_args()
    out = HERE / "out" / args.label
    out.mkdir(parents=True, exist_ok=True)
    runs = []
    for s in load_samples():
        if args.only and s["id"] not in args.only.split(","):
            continue
        cmd = [YTDLP, "--ignore-config", "--no-cache-dir", "-J", "--no-warnings",
               "--use-extractors", args.ies, "--socket-timeout", "10", "--", s["url"]]
        t0 = time.monotonic()
        try:
            p = subprocess.run(cmd, capture_output=True, text=True, timeout=60)
            code, stdout, stderr = p.returncode, p.stdout, p.stderr
        except subprocess.TimeoutExpired:
            code, stdout, stderr = -1, "", "TIMEOUT"
        dt = round(time.monotonic() - t0, 2)
        (out / f"{s['id']}.err").write_text(stderr)
        if code == 0 and stdout.strip():
            (out / f"{s['id']}.json").write_text(stdout)
        runs.append({**s, "tool": "yt-dlp", "exit": code, "secs": dt, "stderr_tail": stderr.strip().splitlines()[-1:]})
        print(f"{s['id']:9} yt-dlp      exit={code:<3} {dt:>6}s  {(stderr.strip().splitlines() or [''])[-1][:150]}")
        if code != 0:
            for tool, suffix, fcmd in fallbacks(s, args.ies):
                runs.append(run_fallback(s, tool, suffix, fcmd, out))
    (out / "runs.json").write_text(json.dumps(runs, indent=2, ensure_ascii=False))


if __name__ == "__main__":
    main()
