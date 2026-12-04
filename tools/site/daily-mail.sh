#!/bin/bash
# Daily mail wrapper (dc-ocxcp): one mail a day to the owner, a SENT/FAILED line per day in
# ~/codex-runs/daily-mail/last.txt. Run from cron at 09:00 local time. A second run on the same
# (local) day does nothing. usage: daily-mail.sh [--dry-run]
set -uo pipefail
export PATH=$HOME/.local/bin:$HOME/.npm-global/bin:$HOME/.cargo/bin:/snap/bin:/usr/local/bin:/usr/bin:/bin:$PATH
here="$(cd "$(dirname "$0")" && pwd)"
D=~/codex-runs/daily-mail; mkdir -p "$D"
today=$(date +%F)
if [ "${1:-}" = "--dry-run" ]; then python3 "$here/daily-mail.py" --dry-run; exit $?; fi
if [ -f "$D/sent-$today" ]; then echo "$(date '+%F %T') SKIPPED: already sent for $today" >> "$D/history.log"; exit 0; fi
out=$(python3 "$here/daily-mail.py" 2>&1); rc=$?
if [ $rc -eq 0 ]; then
  touch "$D/sent-$today"
  line="$(date '+%F %T') SENT: $today"
else
  line="$(date '+%F %T') FAILED: $today (exit $rc): $(echo "$out" | tail -1)"
fi
echo "$line" > "$D/last.txt"; echo "$line" >> "$D/history.log"; echo "$out" >> "$D/history.log"
