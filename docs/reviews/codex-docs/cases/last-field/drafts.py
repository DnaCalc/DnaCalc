import json
import shutil
import subprocess
import time

import pexpect

for name, last_key in [("direct", ""), ("enter", "\r"), ("tab", "\t")]:
    target = name + ".xlsx"
    shutil.copy("planner.xlsx", target)
    terminal = pexpect.spawn("dnacalc", ["tui", target, "--app"],
                             dimensions=(24, 110), timeout=12, encoding="utf-8")
    try:
        terminal.expect("F1 keys")
        for stroke in ["\t", "300000", "\t", "0.08", last_key]:
            if stroke:
                terminal.send(stroke)
                time.sleep(0.25)
        terminal.send("\x13")
        terminal.expect("Saved")
        terminal.send("\x11")
        terminal.expect(pexpect.EOF)
    finally:
        terminal.close()
    report = subprocess.check_output(["dnacalc", "get", target, "B1", "B2", "B4", "--json"])
    cells = json.loads(report)["cells"]
    print(name, "Saved", "exit", terminal.exitstatus,
          [cell["value"]["value"] for cell in cells], "cached", cells[-1]["cached"]["value"])
