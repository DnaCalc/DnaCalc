"""Compare complete terminal frames including colours under the same filename."""
import json
import os
import pexpect
import shutil
import subprocess
from pathlib import Path

os.environ.update(TERM="xterm-256color", COLORTERM="truecolor")
os.environ.pop("NO_COLOR", None)

def cli(*args):
    return json.loads(subprocess.check_output(["dnacalc", *args, "--json"]))

def frame(tag, mode, app):
    shutil.copyfile(tag + ".xlsx", "view.xlsx")
    options = ["tui", "view.xlsx", "--colors", mode] + (["--app"] if app else [])
    with pexpect.spawn("dnacalc", options, dimensions=(24, 110), timeout=15) as term:
        term.expect_exact(b"F1 keys")
        body = term.before
        term.send(b"\x11")
        term.expect(pexpect.EOF)
    assert term.exitstatus == 0
    return body

assert not Path("view.xlsx").exists(), "Use a fresh directory"
for tag in ["loss", "gain", "minus"]:
    file = tag + ".xlsx"
    assert cli("skin", "validate", "results.json", "--workbook", file)["bindings_checked"] == 3
    assert cli("diff", file)["matched"] == 3
    total = cli("get", file, "B4")["cells"][0]["value"]["value"]
    print(tag, total)
    cli("print", file, "--out", tag + ".pdf")
for mode, red in [("terminal", b"38;5;1;49m"), ("workbook", b"38;2;255;0;0;49m")]:
    for app in [False, True]:
        loss, gain, minus = [frame(t, mode, app) for t in ["loss", "gain", "minus"]]
        print(mode, "App" if app else "grid", "identical", loss == gain,
              "red on loss", red in loss, "red on gain", red in gain,
              "explicit signs", minus.count(b"-600.00"), flush=True)
        assert (loss == gain) == app
        assert (red in loss) != app and red not in gain
        assert loss.count(b"600.00") == minus.count(b"-600.00") == (3 if app else 1)
