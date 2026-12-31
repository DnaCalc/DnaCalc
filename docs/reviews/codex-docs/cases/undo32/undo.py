"""Check which loan field changes when undoing the last digit of an open rate."""
import json
import pexpect
import shutil
import subprocess
import time
from pathlib import Path

def cli(*args):
    return json.loads(subprocess.check_output(["dnacalc",*args,"--json"]))

undo, enter, save, esc, back = "\x1a", "\r", "\x13", "\x1b", "\x7f"
for name, actions in [
    ("during", [undo, enter]),
    ("cancel", [undo, esc]),
    ("escape", [esc]),
    ("backspace", [back, enter]),
    ("after", [enter, undo]),
    ("none", [enter]),
    ("redo", [undo, "\x19", enter]),
    ("saved", [undo, enter]),
]:
    path = name + ".xlsx"
    shutil.copyfile("planner.xlsx", path)
    with pexpect.spawn("dnacalc", ["tui", path, "--app"], encoding="utf8",
                       dimensions=(24,110), timeout=15) as terminal:
        terminal.expect_exact("F1 keys")
        for key in ["\t","300000","\t"]:
            terminal.send(key)
            time.sleep(.25)
        if name == "saved":
            terminal.send(save)
            terminal.expect_exact("Saved")
            first = cli("get",path,"B1","B2")["cells"]
            assert [c["value"]["value"] for c in first] == [300000,0.05]
        for key in ["0.08","5"] + actions:
            terminal.send(key)
            time.sleep(.25)
        terminal.send(save)
        terminal.expect_exact("Saved")
        terminal.send("\x11")
        terminal.expect(pexpect.EOF)
    assert terminal.exitstatus == 0
    cells = cli("get",path,"B1","B2","B3","B4")["cells"]
    values = [c["value"]["value"] for c in cells]
    assert cells[-1]["cached"] == cells[-1]["value"]
    print(name,values,cli("diff",path)["matched"],flush=True)
    cli("print",path,"--out",name+".pdf")
