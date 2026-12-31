"""Repeat on private terminal copies of refunds.xlsx. No system clipboard needed."""
from io import StringIO
from pathlib import Path
import json
import re
import shutil
import subprocess

import pexpect

cut, copy, visible, escape = "\x18", "\x03", "\x1b;", "\x1b"
down, extend_right, extend_down = "\x1b[B", "\x1b[1;2C", "\x1b[1;2B"
next_sheet, paste, undo, redo = "\x1b[6;5~", "\x16", "\x1a", "\x19"
save, quit_key = "\x13", "\x11"
all_rows, none, cleared = [340, 550, 890], [0, 0, 0], [340, 0, 340]
retry = [cut, visible, cut]

def cli(*args):
    return json.loads(subprocess.check_output(["dnacalc", *args, "--json"]))

for name, marks, after, desk, bank in [
    ("again", retry, [], none, all_rows),
    ("only", [visible, cut], [], all_rows, none),
    ("cancel", retry + [escape], [], all_rows, none),
    ("copy", [cut, visible, copy], [], all_rows, cleared),
    ("recover", retry + [escape, copy], [], all_rows, cleared),
    ("undo", retry, [undo], all_rows, none),
    ("redo", retry, [undo, redo], none, all_rows),
]:
    path = name + ".xlsx"
    shutil.copyfile("refunds.xlsx", path)
    output = StringIO()
    with pexpect.spawn("dnacalc", ["tui", path, "--locale", "en-US"],
                       dimensions=(26, 126), encoding="utf8", timeout=20) as term:
        term.logfile_read = output
        term.expect_exact("F1 keys")
        for key in [down, extend_right, extend_right, extend_down, extend_down] + marks:
            term.send(key)
        for key in [next_sheet, down, paste, escape] + after + [save]:
            term.send(key)
        term.expect_exact("Saved")
        term.send(quit_key)
        term.expect(pexpect.EOF)
    assert term.exitstatus == 0
    text = re.sub(r"\x1b\[[0-9;?]*[a-zA-Z]", "", output.getvalue()).replace(" ", "")
    refused = "Selectonerectangularrangeofworksheetcells" in text
    result = cli("diff", path)
    totals = {x["cell"]: x["calculated"]["value"] for x in result["cells"]}
    print(name, "rectangle message", refused, totals, flush=True)
    assert result["matched"] == result["formula_cells"] == 6
    assert totals == {f"{sheet}!B{r}": v for sheet, amounts in [("Desk", desk), ("Bank", bank)]
                      for r, v in enumerate(amounts, 8)}
    cli("print", path, "--out", name + ".pdf")
