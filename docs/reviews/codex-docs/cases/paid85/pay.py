"""Select the two total cells and press Alt+=. Then post the receipt for Tea."""
import json
import pexpect
import shutil
import subprocess

def cli(*args):
    return json.loads(subprocess.check_output(["dnacalc", *args, "--json"]))

def check(tag):
    path = tag + ".xlsx"
    cells = cli("get", path, "B5", "C5", "B6", "E1")["cells"]
    report = cli("diff", path)
    assert report["matched"] == report["formula_cells"]
    cli("print", path, "--out", tag + ".pdf")
    print(tag, report["matched"], [(c.get("formula"), c["value"].get("value")) for c in cells], flush=True)

def total(source, tag, keys):
    path = tag + ".xlsx"
    shutil.copyfile(source + ".xlsx", path)
    with pexpect.spawn("dnacalc", ["tui", path, "--locale", "en-US"], dimensions=(26, 126),
                       timeout=20, encoding="utf8") as term:
        term.expect_exact("F1 keys")
        for key in ["\x07", "B5:C5", "\r"] + keys + ["\x13"]:
            term.send(key)
        term.expect_exact("Saved")
        term.send("\x11")
        term.expect(pexpect.EOF)
    assert term.exitstatus == 0
    check(tag)
    cli("set", path, "C3", "2250", "--out", tag + "-posted.xlsx")
    check(tag + "-posted")

for source in ("blank", "zero", "error", "empty", "paid"):
    total(source, source + "-sum", ["\x1b="])
    total(source, source + "-full", ["=SUM(B2:B4)", "\x1b[13;5u"])
