"""Run on copies in private terminals. Needs pexpect and the Linux CLI on PATH."""
import json
import pexpect
import shutil
import subprocess

def cli(*args):
    return json.loads(subprocess.check_output(["dnacalc", *args, "--json"]))

right, down, extend = "\x1b[C", "\x1b[B", "\x1b[1;2B"
visible, autosum, enter, commit = "\x1b;", "\x1b=", "\r", "\x1b[13;5u"
for source, trial, keys in [
    ("split", "enter", [visible, autosum, enter]),
    ("split", "both", [visible, autosum, commit]),
    ("split", "range", [autosum]),
    ("together", "adjacent", [visible, autosum, enter]),
    ("hidden", "manual", [visible, autosum, enter]),
    ("hidden", "manual-both", [visible, autosum, commit]),
]:
    filename = trial + ".xlsx"
    shutil.copyfile(source + ".xlsx", filename)
    with pexpect.spawn("dnacalc", ["tui", filename], dimensions=(24,128),
                       encoding="utf8", timeout=15) as p:
        p.expect_exact("F1 keys")
        for key in [right*3, down, extend] + keys:
            p.send(key)
        p.send("\x13")
        p.expect_exact("Saved")
        print(trial, "first formula displayed", "=SUM(B2:C2)" in p.before,
              "occupied", "destination" in p.before)
        p.send("\x11")
        p.expect(pexpect.EOF)
    assert p.exitstatus == 0
    rows = cli("get", filename, "D2", "D3", "D4", "D5", "D6")["cells"]
    print(trial, [r.get("value", {}).get("value") for r in rows], cli("diff", filename)["matched"],flush=True)
    cli("print", filename, "--out", trial+".pdf")
