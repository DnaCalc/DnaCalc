#!/bin/sh
# Browser smoke for the daily page (dc-4e705): load /daily/#p=newcomer-01&g=0 in headless Chromium
# against a served pack and check the page reveals Excel's answer with the guess made.
# usage: daily-smoke.sh <base-url>   e.g. http://127.0.0.1:8080/  or  https://dnacalc.com/
set -eu
base="${1:?usage: daily-smoke.sh <base-url>}"
browser="${BROWSER:-$(command -v chromium-browser || command -v chromium || command -v google-chrome)}"
profile="$(mktemp -d)"
trap 'rm -rf "$profile"' EXIT
dump() { "$browser" --headless=new --no-sandbox --disable-gpu --user-data-dir="$profile" \
  --virtual-time-budget=4000 --dump-dom "$1" 2>/dev/null; }
fail() { echo "DAILY SMOKE failed: $1"; exit 1; }
page="$(dump "${base}daily/#p=newcomer-01&g=0")"
echo "$page" | grep -q 'id="daily-formula">=1+TRUE<' || fail "formula not shown"
echo "$page" | grep -q 'id="daily-answer">2<' || fail "Excel's answer not shown"
echo "$page" | grep -q 'id="daily-verdict"[^>]*>\(Right\.\|Not this time\.\)<' || fail "no verdict for the guess in the link"
echo "$page" | grep -q 'href="https://dnacalc.com/onecalc/#f=%3D1%2BTRUE&amp;from=daily:newcomer-01&amp;g=0"' || fail "Formula Explorer link (with the guess) missing"
count="$(echo "$page" | grep -o 'data-choice="[0-3]"' | wc -l)"
[ "$count" -eq 4 ] || fail "expected 4 answer buttons, saw $count"
plain="$(dump "${base}daily/#p=newcomer-01")"
echo "$plain" | grep -q 'id="daily-result"[^>]* hidden' || fail "answer visible before choosing"
echo "$plain" | grep -q 'href="https://dnacalc.com/onecalc/#f=%3D1%2BTRUE&amp;from=daily:newcomer-01&amp;guess=1"' || fail "Formula Explorer link before a guess must hold the answer back"
echo "DAILY SMOKE passed: $base"
