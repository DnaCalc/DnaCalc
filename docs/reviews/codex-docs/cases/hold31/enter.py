"""Confirm a single error in the invoice, plus escape and undo controls."""
import json
import pexpect
import shutil
import subprocess
from pathlib import Path

def cli(*args):
    return json.loads(subprocess.check_output(["dnacalc", *args, "--json"]))

def inspect(book):
    rows = cli("get", book, "B2", "B3", "B4", "B5", "C2")["cells"]
    print(book, [r["value"] for r in rows], flush=True)
    assert cli("diff", book)["matched"] == 3
    cli("print", book, "--out", book + ".pdf")
    return [r["value"] for r in rows]

for name in ("missing", "blocked", "division", "na", "sale"):
    src = name + ".xlsx"
    before = inspect(src)
    for mode, keys in [("enter", ["\r"]), ("cancel", ["\x1b"]), ("undo", ["\r","\x1a"])]:
        file = name + "-" + mode + ".xlsx"
        shutil.copyfile(src, file)
        with pexpect.spawn("dnacalc", ["tui",file], dimensions=(26,120),
                           encoding="utf8", timeout=15) as p:
            p.expect_exact("F1 keys")
            p.send("\x1b[C\x1b[B")
            p.send("\x1bOQ")
            p.expect_exact("Edit")
            for key in keys:
                p.send(key)
            p.send("\x13")
            p.expect_exact("Saved")
            p.send("\x11")
            p.expect(pexpect.EOF)
        assert p.exitstatus == 0
        after = inspect(file)
        if mode == "enter" and name in ("missing","blocked"):
            assert after[0]["type"] == "text" and after[2]["value"] == 25 and after[3]["value"] == 0
        else:
            assert before == after
