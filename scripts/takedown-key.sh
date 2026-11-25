#!/usr/bin/env bash
# Print the takedown-list line for a link (docs: /ban-quyen procedure).
#
#   scripts/takedown-key.sh 'https://vt.tiktok.com/ZSa1b2/'
#   → tiktok:7301234567890123456
#
# The list is matched on the post id the extractor returns, which is not
# always visible in the link (short links, Instagram shortcodes, Facebook
# share links). So ask a running PasteGo: it opens the link the same way it
# does for visitors. Add the printed line to the TAKEDOWN_FILE; the server
# picks it up within a minute.
#
# Needs a running server (default http://127.0.0.1:8080, or PASTEGO=…) and
# python3. Counts against that server's rate limit like any analysis.
set -euo pipefail
[ $# -eq 1 ] || { echo "usage: $0 <link to the post>" >&2; exit 2; }
SERVER=${PASTEGO:-http://127.0.0.1:8080}

body=$(python3 -c 'import json, sys; print(json.dumps({"url": sys.argv[1]}))' "$1")
answer=$(curl -sS -H 'Content-Type: application/json' --data-binary "$body" "$SERVER/api/resolve")
python3 -c '
import json, sys
data = json.loads(sys.argv[1])
if "error" in data:
    code = data["error"]["code"]
    if code == "CONTENT_REMOVED":
        print("already on the takedown list", file=sys.stderr)
    else:
        print(f"could not analyse the link: {code}", file=sys.stderr)
    sys.exit(1)
print(data["platform"] + ":" + data["id"])
' "$answer"
