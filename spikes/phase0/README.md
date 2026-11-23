# Phase 0 spike

Script thử nghiệm, **không phải code sản phẩm**. Kết quả: [docs/phases/phase-0-summary.md](../../docs/phases/phase-0-summary.md).

## Chạy

```bash
cd spikes/phase0
uv venv .venv && uv pip install --python .venv/bin/python "yt-dlp[default]" curl_cffi gallery-dl
.venv/bin/python -I extract.py --label local      # yt-dlp -J cho từng mẫu trong samples.txt
.venv/bin/python -I analyze.py --label local      # phân tích định dạng + thử CDN
```

Trên VM Oracle: dùng `--label oracle`. Kết quả thô nằm ở `out/<label>/` (bị `.gitignore` vì chứa URL CDN có chữ ký).

Lưu ý: `analyze.py` đọc thêm `*.gdl.json` (gallery-dl `-j`) và `*.img.json` (yt-dlp `--ignore-no-formats-error`) — xem các lệnh trong phase-0-summary.
