#!/usr/bin/env python3
"""Daily 'What does Excel say?' mail (dc-ocxcp). Sends one plain-text mail to the owner through the
koderbot Outlook channel (`openclaw message send`). Picks the puzzle the page docs/site/daily.js
shows for the UTC date; the shuffle repeats daily.js exactly.

  daily-mail.py [--date YYYY-MM-DD] [--dry-run]

No credentials are read here; openclaw holds the sign-in. The owner always receives it. Further
recipients (owner 2026-12-06) come from ~/.config/dnacalc/daily-mail-recipients on the sending host,
one address per line, '#' comments allowed, so no address beyond the owner's sits in this public
repository. A subscription database replaces that file later (dc-ocxcp follow-up)."""
import datetime
import json
import subprocess
import urllib.parse
import sys
from pathlib import Path

TO = "govert@dnakode.com"
EXTRA = Path.home() / ".config/dnacalc/daily-mail-recipients"


def recipients():
    """The owner first, then each address in EXTRA (missing file: the owner only)."""
    out = [TO]
    if EXTRA.is_file():
        for line in EXTRA.read_text(encoding="utf-8").splitlines():
            addr = line.split("#", 1)[0].strip()
            if "@" in addr and addr not in out:
                out.append(addr)
    return out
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


def cycle_order(puzzles, cycle):
    """The days' order for one cycle of len(puzzles) days: daily.js's cycleOrder exactly (owner
    2026-12-07: mix the levels). Sorted by FNV-1a of "<id>/<cycle>", ties by position; a cycle never
    starts with the puzzle that ended the one before."""
    def raw(c):
        return sorted(range(len(puzzles)), key=lambda i: (seed(f"{puzzles[i]['id']}/{c}"), i))
    order = raw(cycle)
    if len(order) > 2 and order[0] == raw(cycle - 1)[-1]:
        order[0], order[1] = order[1], order[0]
    return order


def puzzle_for(date):
    puzzles = json.loads(DATA.read_text(encoding="utf-8"))["puzzles"]
    day = (date - datetime.date(1970, 1, 1)).days
    n = len(puzzles)
    return puzzles[cycle_order(puzzles, day // n)[day % n]]


def explorer_link(p):
    """The Formula Explorer link daily.js writes before a guess (fxi1 pick 13)."""
    formula = urllib.parse.quote(p["formula"], safe="-_.~")
    return f"{EXPLORER}#f={formula}&from=daily:{urllib.parse.quote(p['id'], safe='-_.~')}&guess=1"


LEVELS = {
    "newcomer": "Newcomer level (1 of 3, the gentlest)",
    "practitioner": "Practitioner level (2 of 3)",
    "expert": "Expert level (3 of 3, the trickiest)",
}
UNSUBSCRIBE = f"mailto:{TO}?subject=Unsubscribe%20me%20from%20What%20does%20Excel%20say"


SUBJECT_FORMULA_MAX = 60


def subject(p):
    """Sentence case, with the formula itself when it is short. The Outlook channel takes a first
    line `Subject: <text>` as the subject and leaves it out of the body (koderbot's microsoft-graph
    plugin, src/subject.ts, owner 2026-12-09)."""
    if len(p["formula"]) <= SUBJECT_FORMULA_MAX:
        return f"What does Excel say about {p['formula']}?"
    return f"What does Excel say? Today's {p['topic'].capitalize()} puzzle"


def compose(date):
    """Plain text laid out for mail readers with proportional fonts: no column alignment, one
    URL per line (mail clients turn them into links), blank lines between the parts. The body
    starts with the question, so the inbox preview shows the puzzle, not the title again (owner
    2026-12-09: the all-caps title repeated in the preview read as shouting)."""
    p = puzzle_for(date)
    choices = order(p)
    level = LEVELS.get(p["tier"], p["tier"].capitalize() + " level")
    lines = [
        f"Subject: {subject(p)}",
        "",
        p["question"],
        "",
        f"{level}  ·  {p['topic'].capitalize()}  ·  {date.strftime('%A')} {date.day} {date.strftime('%B %Y')}",
        "",
    ]
    if len(p["formula"]) > SUBJECT_FORMULA_MAX:
        lines += ["Today's formula:", "", f"        {p['formula']}", ""]
    lines += [
        "Your guess? Tap one to see whether Excel agrees:",
        "",
    ]
    for n, text in enumerate(choices):
        lines += [f"  {'ABCD'[n] if n < 4 else n + 1}.  {text}", f"      {PAGE}#p={p['id']}&g={n}", ""]
    lines += [
        "Rather poke at it first?",
        f"  The puzzle page: {PAGE}#p={p['id']}",
        "  Or the Formula Explorer, which keeps the answer hidden until you guess:",
        f"  {explorer_link(p)}",
        "",
        "A new formula arrives tomorrow morning.",
        "",
        "--",
        "DNA Calc · https://dnacalc.com",
        f"Unsubscribe: {UNSUBSCRIBE}",
        "(or just reply with the word stop)",
        "",
    ]
    return "\n".join(lines)


def main(argv):
    date = datetime.datetime.now(datetime.timezone.utc).date()
    if "--date" in argv:
        date = datetime.date.fromisoformat(argv[argv.index("--date") + 1])
    message = compose(date)
    to_list = recipients()
    if "--dry-run" in argv:
        print(f"recipients: {len(to_list)}")
        print(message)
        return 0
    worst = 0
    for n, to in enumerate(to_list, 1):
        result = subprocess.run(
            ["openclaw", "message", "send", "--channel", "outlook", "--target", to, "--message", message],
            capture_output=True, text=True, timeout=180,
        )
        tail = (result.stdout + result.stderr).strip().splitlines()[-3:]
        print(f"recipient {n}: exit {result.returncode}")
        print("\n".join(tail))
        worst = worst or result.returncode
    return worst


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
