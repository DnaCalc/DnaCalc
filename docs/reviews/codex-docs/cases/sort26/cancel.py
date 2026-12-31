"""Start beside orders.xlsx. Save a fresh copy after each command sequence."""
import json
import pexpect
import shutil
import subprocess
import time

selection = ["\x1b[C", "\x1b[1;2B", "\x1b[1;2B"]
visible, escape, delete, undo = "\x1b;", "\x1b", "\x1b[3~", "\x1a"
sort = ["/", "Sort Ascending", "\r"]
for tag, keys in [
    ("direct", [visible, delete]),
    ("cancel", [visible] + sort + [escape, delete]),
    ("restore", [visible] + sort + [escape, delete, undo]),
    ("rectangle", sort + [escape, delete]),
    ("back", [visible] + sort + ["\x1b[B", "\r", undo]),
    ("after", [visible] + sort + ["\x1b[B", "\r", undo, delete])
]:
    path = tag + ".xlsx"
    shutil.copyfile("orders.xlsx", path)
    with pexpect.spawn("dnacalc", ["tui", path], dimensions=(26,126), timeout=10, encoding="utf8") as p:
        p.expect("F1 keys")
        for key in selection + keys:
            p.send(key)
            if key == escape:
                time.sleep(.35)
        p.send("\x13")
        p.expect("Saved")
        p.send("\x11")
        p.expect(pexpect.EOF)
    assert p.exitstatus == 0
    command = ["dnacalc", "get", path, "B1", "B2", "B3", "B4", "B5", "B6", "G1", "G2", "G3", "--json"]
    results = json.loads(subprocess.check_output(command))["cells"]
    count = json.loads(subprocess.check_output(["dnacalc","diff",path,"--json"]))["matched"]
    print(tag, [c.get("value", {}).get("value") for c in results], count)
