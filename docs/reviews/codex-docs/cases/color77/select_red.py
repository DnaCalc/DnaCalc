"""Run beside the four input workbooks with pexpect installed and dnacalc on PATH."""
from io import StringIO
import json
import os
import pexpect
import re
import shutil
from subprocess import check_output

os.environ.update(TERM="xterm-256color", COLORTERM="truecolor")
os.environ.pop("NO_COLOR", None)

def trial(style, ref, repeat=""):
    name = style + "-" + ref + repeat + ".xlsx"
    shutil.copyfile(style + ".xlsx", name)
    text = StringIO()
    with pexpect.spawn("dnacalc", ["tui", name, "--colors", "workbook", "--locale", "en-US"],
                       encoding="utf8", dimensions=(20, 126), timeout=20) as term:
        term.logfile_read = text
        term.expect_exact("F1 keys")
        for value in ["150", "65"]:
            assert re.search(r"38;2;255;0;0[;0-9]*m +\(" + value + r"\.00\)", text.getvalue())
        keys = ["\x07", ref, "\r", "/", "Filter by Selected Cell's Font Color", "\r"]
        if repeat == "-undo":
            keys.append("\x1a")
        if repeat == "-again":
            keys.extend(["/", "Reapply Filter", "\r"])
        for key in keys:
            term.send(key)
        term.send("\x13")
        term.expect_exact("Saved")
        term.send("\x11")
        term.expect(pexpect.EOF)
    assert term.exitstatus == 0
    values = json.loads(check_output(["dnacalc", "get", name, "A7", "A8", "--json"]))
    print(name, [cell["value"]["value"] for cell in values["cells"]], flush=True)

for ref in ("A2", "A4"):
    for style in ("mix", "font", "format", "rule"):
        trial(style, ref)
    trial("mix", ref, "-undo")
    trial("mix", ref, "-again")
