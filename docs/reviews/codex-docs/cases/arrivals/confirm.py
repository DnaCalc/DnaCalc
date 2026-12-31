"""Press F2 and Enter in private terminals on independent copies."""
import json
from pathlib import Path
from shutil import copyfile
from subprocess import check_output
import pexpect

right, down, edit, enter = b"\x1b[C", b"\x1b[B", b"\x1bOQ", b"\r"
esc, save, quit_key = b"\x1b", b"\x13", b"\x11"

def check(label, locale, edits):
    file = label + ".xlsx"
    if Path(file).exists():
        raise SystemExit("Start with only arrivals.xlsx")
    copyfile("arrivals.xlsx", file)
    args = ["tui", file, "--locale", locale]
    with pexpect.spawn("dnacalc", args, dimensions=(24, 110), timeout=10) as p:
        p.expect(b"keys")
        for key in [right, down, *edits, save, quit_key]:
            p.send(key)
            try:
                while p.read_nonblocking(65536, timeout=0.17):
                    pass
            except (pexpect.TIMEOUT, pexpect.EOF):
                pass
        p.expect(pexpect.EOF)
        p.close()
        assert p.exitstatus == 0
    rows = check_output(["dnacalc", "text", file], text=True)
    print(label, *[r for r in rows.splitlines() if "!B" in r], sep="\n")
    result = check_output(["dnacalc", "diff", file, "--locale", locale, "--json"])
    print("Matched", json.loads(result)["matched"])

if __name__ == "__main__":
    check("first", "fi-FI", [edit, enter])
    check("confirmed", "fi-FI", [edit, enter] * 4)
    check("cancelled", "fi-FI", [edit, esc])
    check("english", "en-US", [edit, enter] * 4)
