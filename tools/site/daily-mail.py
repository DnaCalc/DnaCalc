#!/usr/bin/env python3
"""Daily 'What does Excel say?' mail (dc-ocxcp). Sends one plain-text mail to the owner through the
koderbot Outlook channel (`openclaw message send`). Picks the puzzle the page docs/site/daily.js
shows for the UTC date; the shuffle repeats daily.js exactly.

  daily-mail.py [--date YYYY-MM-DD] [--dry-run]

No credentials are read here; openclaw holds the sign-in. The recipient is fixed."""
import datetime
import json
import subprocess
import urllib.parse
import sys
from pathlib import Path

TO = "govert@dnakode.com"
PAGE = "https://dnacalc.com/daily/"
EXPLORER = "https://dnacalc.com/onecalc/"
DATA = Path(__file__).resolve().parents[2] / "docs/fun/daily-puzzles.json"
M32 = 0xFFFFFFFF


def imul(a, b):
    return (a * b) & M32


def seed(pid):
    h = 0x811C9DC5
    for ch in (ord(c) for c in pid):
        h ^= ch
        h = imul(h, 0x01000193)
    return h


def order(p):
    items = [p["answer"]] + list(p["wrong"])
    a = seed(p["id"])

    def nxt():
        nonlocal a
        a = (a + 0x6D2B79F5) & M32
        t = a
        t = imul(t ^ (t >> 15), t | 1)
        t ^= (t + imul(t ^ (t >> 7), t | 61)) & M32
        return ((t ^ (t >> 14)) & M32) / 4294967296

    for i in range(len(items) - 1, 0, -1):
        j = int(nxt() * (i + 1))
        items[i], items[j] = items[j], items[i]
    return items


def puzzle_for(date):
    puzzles = json.loads(DATA.read_text(encoding="utf-8"))["puzzles"]
    day = (date - datetime.date(1970, 1, 1)).days
    return puzzles[day % len(puzzles)]


def explorer_link(p):
    """The Formula Explorer link daily.js writes before a guess (fxi1 pick 13)."""
    formula = urllib.parse.quote(p["formula"], safe="-_.~")
    return f"{EXPLORER}#f={formula}&from=daily:{urllib.parse.quote(p['id'], safe='-_.~')}&guess=1"


def compose(date):
    p = puzzle_for(date)
    choices = order(p)
    lines = [
        f"What does Excel say? {date.isoformat()}",
        "",
        f"{p['tier'].capitalize()} · {p['topic']}",
        "",
        p["formula"],
        "",
        p["question"],
        "",
        "Click your guess to see whether Excel agrees:",
    ]
    for n, text in enumerate(choices):
        lines.append(f"  {text}  ->  {PAGE}#p={p['id']}&g={n}")
    lines += [
        "",
        f"Or open the puzzle and experiment first: {PAGE}#p={p['id']}",
        f"Or try the formula in the Formula Explorer, answer held back until you guess: {explorer_link(p)}",
        "",
    ]
    return "\n".join(lines)


def main(argv):
    date = datetime.datetime.now(datetime.timezone.utc).date()
    if "--date" in argv:
        date = datetime.date.fromisoformat(argv[argv.index("--date") + 1])
    message = compose(date)
    if "--dry-run" in argv:
        print(message)
        return 0
    result = subprocess.run(
        ["openclaw", "message", "send", "--channel", "outlook", "--target", TO, "--message", message],
        capture_output=True, text=True, timeout=180,
    )
    tail = (result.stdout + result.stderr).strip().splitlines()[-3:]
    print("\n".join(tail))
    return result.returncode


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
