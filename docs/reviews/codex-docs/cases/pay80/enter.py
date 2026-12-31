"""Exercise two equivalent deposit fields in fresh terminal sessions."""
import json
from pathlib import Path
import shutil
import subprocess
import time
import pexpect


def enter(kind, mode, label, amount, locale):
    base = kind + "-" + mode
    file = base + "-" + label + ".xlsx"
    shutil.copyfile(base + ".xlsx", file)
    options = [] if locale == "en-US" else ["--locale", locale]
    with pexpect.spawn("dnacalc", ["tui", file, "--app", *options],
                       dimensions=(26, 126), encoding="utf8", timeout=15) as term:
        term.expect("Tab next")
        keys = [amount, "\r"]
        if mode == "batched":
            keys += ["\x1b[F", "\x1b[Z", "\r"]
        for key in keys:
            term.send(key)
            time.sleep(.10)
        time.sleep(.45)
        term.send("\x13")
        term.expect("Saved")
        term.send("\x11")
        term.expect(pexpect.EOF)
    assert term.exitstatus == 0

    def cli(verb, *args):
        raw = subprocess.check_output(["dnacalc", verb, file, *args, *options, "--json"])
        return json.loads(raw)

    cells = cli("get", "B2", "B3", "B4", "B5", "B6")["cells"]
    assert all(x["value"] == x["cached"] for x in cells)
    results = [x["value"]["value"] for x in cells]
    assert cli("diff")["matched"] == 5
    assert cli("print", "--out", file + ".pdf")["pages"] == 1
    print(file, results, flush=True)


for label, amount, locale in [
    ("comma", "1,000", "en-US"), ("plain", "1000", "en-US"),
    ("cents", "1,000.50", "en-US"), ("decimal", "1000,50", "de-DE"),
    ("full", "2,000", "en-US")
]:
    for mode in ("live", "batched"):
        for kind in ("amount", "cell"):
            enter(kind, mode, label, amount, locale)
