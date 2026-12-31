"""Run in an empty test directory beside the four workbooks, with Python 3 and pexpect."""
import io
import json
import os
from pathlib import Path
import pexpect
import re
import shutil
from subprocess import check_output

os.environ.update(TERM="xterm-256color", COLORTERM="truecolor")
os.environ.pop("NO_COLOR", None)


def cli(*args):
    return json.loads(check_output(["dnacalc", *args, "--json"]))


def screen(term, capture):
    try:
        while True:
            term.read_nonblocking(65536, timeout=.25)
    except pexpect.TIMEOUT:
        pass
    cells = [[" "] * 126 for _ in range(18)]
    for row, col, text in re.findall(r"\x1b\[(\d+);(\d+)H(.*?)(?=\x1b\[\d+;\d+H|$)",
                                     capture.getvalue(), re.S):
        text = re.sub(r"\x1b(?:\[[0-9;?<>:]*[a-zA-Z]|\]0;[^\x07]*\x07)", "", text)
        start = int(col) - 1
        cells[int(row) - 1][start:start + len(text)] = text
    return ["".join(line).rstrip() for line in cells]


def trial(mode, tag, ref, undo=False):
    shutil.copyfile(tag + ".xlsx", "book.xlsx")
    out = mode + "-" + tag + ("-direct" if "!" in ref else "-undo" if undo else "")
    with pexpect.spawn("dnacalc", ["tui", "book.xlsx", "--colors", mode],
                       dimensions=(18, 126), encoding="utf8", timeout=15) as term:
        capture = io.StringIO()
        term.logfile_read = capture
        term.expect_exact("F1 keys")
        for key in ("\x07", ref, "\r"):
            term.send(key)
        before = screen(term, capture)
        assert "B3" in before[0] and "100" in before[0], before
        term.send("150")
        term.send("\r")
        after = screen(term, capture)
        assert "600" in after[5], after
        print(out, before[0], after[5], after[16], flush=True)
        data = capture.getvalue()
        Path(out + ".txt").write_text("\n".join(before + after))
        if undo:
            term.send("\x1a")
        term.send("\x13")
        term.expect_exact("Saved")
        term.send("\x11")
        term.expect(pexpect.EOF)
    assert term.exitstatus == 0
    file = out + ".xlsx"
    Path("book.xlsx").rename(file)
    cells = cli("get", file, "Invoice!B4", "Rates!B4", "Paid!B4")["cells"]
    print([cell["value"]["value"] for cell in cells], cli("diff", file)["matched"])
    cli("print", file, "--out", out + ".pdf")
    return data


assert not Path("book.xlsx").exists()
for mode in ("terminal", "workbook"):
    old = trial(mode, "old", "UnitPrice")
    new = trial(mode, "new", "UnitPrice")
    print(mode, "identical before save", old == new, flush=True)
    assert "Paid" not in old and "Rates" not in new
    assert "Paid" in trial(mode, "shown", "UnitPrice")
    trial(mode, "deep", "UnitPrice")
    trial(mode, "old", "Rates!B3")
    trial(mode, "old", "UnitPrice", True)
