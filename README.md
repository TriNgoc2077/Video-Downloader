# PasteGo

**Paste a link. Get the video.**

PasteGo is a small, fast web app that saves videos and photos from **Instagram, Facebook, TikTok, X and YouTube Shorts**: paste a share link (or the whole chat message it came in), pick a quality, and the file lands on your phone. No accounts, no ads and no "please wait 30 seconds".

It is built phone-first: it installs as a PWA, appears in Android's **Share** menu, and can save straight to your Photos.

> **Personal & learning project.** I built PasteGo to learn Rust and to scratch my own itch. It runs privately for me and a few friends, behind a secret unlock link. It is **not a public service**, and I don't encourage commercial use. See [Before you fork it](#before-you-fork-it).

## What it does

| Platform | What you get |
|---|---|
| **TikTok** | Videos without the watermark, photo slideshows, and the slideshow's music |
| **Instagram** | Reels, videos, carousels (every photo and video in a post) |
| **Facebook** | Videos and Reels, up to the best quality the post has (1440p seen) |
| **YouTube** | Shorts and other videos up to 3 minutes, in 1080p or 720p |
| **X (Twitter)** | Videos in every size the post has, and full-size photos |

And around that:

- **Paste the whole message.** `lol look at this https://vt.tiktok.com/ZS…/ 😂` works: the server finds the first supported link in the text.
- **HD without re-encoding.** When the best quality comes as separate picture and sound files, ffmpeg joins them on the fly (`-c copy`). It is fast, and the quality stays the original.
- **"Download all"** for carousels, either as one ZIP or saved to Photos one by one.
- **Nothing is stored.** Every file streams from the platform's CDN through the server to you. No disk, no database, no history.
- **English and Vietnamese**, same addresses, with an `EN | VI` switch (a cookie remembers it; the browser language decides the first visit).
- **Light and dark themes**, and a perfect Lighthouse score on mobile.

## How it works

```
 phone ──paste link──► PasteGo (Rust / axum)
                          │
                          ├─ 1. clean the link, check it against a whitelist,
                          │     open short links hop by hop (no SSRF)
                          ├─ 2. yt-dlp / gallery-dl: what files are there?
                          ├─ 3. pick the best options, seal them into
                          │     short-lived encrypted download tokens
                          ▼
 phone ◄──stream──── /dl/<token> ◄── platform CDN
                     (ffmpeg joins picture + sound when needed)
```

A few details I enjoyed building:

- **YouTube's CDN** serves a whole-file request slowly and then resets it. Asked for 10 MB at a time, it is fast. So for YouTube the server fetches the video in `Range` chunks and pipes them into ffmpeg's stdin, and a 35 MB Short is ready in about 5 seconds instead of more than a minute.
- **Download tokens** are encrypted (AEAD) and expire after an hour, so a link can't be edited to fetch anything else.
- **Private mode.** With `ACCESS_KEY` set, a browser has to open `/unlock?key=…` once. Everyone else gets a plain `404`, as if the site were not there.
- **Self-updating extractors.** Dependabot opens a PR when a new yt-dlp is out. CI builds the real image and checks that it starts, and merging the PR deploys it.

## Stack

**Rust** (axum, tokio, reqwest, askama) · **yt-dlp** + **gallery-dl** · **ffmpeg** · **Deno** (for YouTube's JS challenge) · plain JS, no build step · Docker on **Render** · GitHub Actions + Dependabot

## Run it locally

You need Rust (stable), Python 3, and ffmpeg.

```bash
scripts/dev-setup.sh        # yt-dlp + gallery-dl into ./.venv, creates .env
cargo run                   # http://localhost:8080
```

YouTube also needs [Deno](https://deno.com) on your `PATH`. Without it, YouTube works but is throttled.

Or run the same image that runs in production:

```bash
docker build -t pastego .
docker run --rm -p 8080:10000 -e TOKEN_KEY="$(openssl rand -base64 32)" pastego
```

Every setting is an environment variable, documented in [`.env.example`](.env.example).

### Tests

```bash
cargo test                          # unit + integration tests (fake CDN, fake extractors)
cargo test -- --ignored             # live tests against the real platforms
cd tests/ui && npx playwright test  # browser tests: Android Chrome + iPhone Safari (emulated)
```

## Deploy

One free Docker service on Render, kept awake by UptimeRobot. The step-by-step runbook is in [docs/ops/deploy-render.md](docs/ops/deploy-render.md).

## Docs

The project docs are written in Vietnamese (my first language). Browser translation handles them well.

- [Plan, roadmap and decisions](docs/PLAN.md)
- [System design](docs/system-design.md)
- [Phase summaries and plans](docs/phases/)
- [Learning Rust through this project](docs/learn-rust/README.md): one note per milestone, for beginners

## Before you fork it

The code is **MIT-licensed**, so you are free to use it, change it, and yes, even run it commercially. I'd rather you didn't, and if you try, here is what's waiting for you:

- **Privacy law.** A public downloader processes visitors' IP addresses and sends data across borders (the server, the platforms' CDNs). Depending on where you and your users are, you need consent, a real privacy policy, and maybe paperwork with your regulator.
- **Copyright and platform terms.** You will get takedown requests. Instagram, Facebook, TikTok and YouTube all forbid downloading in their terms of service.
- **Money.** Most ad networks don't accept downloader sites.

If you get through all of that, the site is yours. You've earned it. 🏆

PasteGo is not affiliated with, endorsed by, or connected to Meta, TikTok/ByteDance, or Google/YouTube. Only download what you have the right to download.

## License

[MIT](LICENSE) © 2026 Tri Ngoc
