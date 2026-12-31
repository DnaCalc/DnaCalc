"""Compare typing, choosing, cancelling, undoing and pasting one product."""
import json
import pexpect
import shutil
import subprocess

def cli(*args):
    return json.loads(subprocess.check_output(["dnacalc", *args, "--json"]))

def run(mode, tag, keys, undo=False, grid=False):
    stem = mode + "-" + tag
    name = stem + ".xlsx"
    shutil.copyfile(mode + ".xlsx", name)
    with pexpect.spawn("dnacalc", ["tui", name] + ([] if grid else ["--app"]),
                       timeout=10, dimensions=(26, 126), encoding="utf8") as term:
        term.delaybeforesend = 0.15
        term.expect_exact("F1 keys" if grid else "Tab next")
        for key in keys:
            term.send(key)
        if mode == "batched" and not grid:
            for key in ["\x1b[F", "\x1b[Z", "\r"]:
                term.send(key)
        if undo:
            term.send("\x1a")
        term.send("\x13")
        term.expect_exact("Saved")
        term.send("\x11")
        term.expect(pexpect.EOF)
    assert term.exitstatus == 0
    row = cli("get", name, "B1", "B3", "B4")["cells"]
    assert all(c["cached"] == c["value"] for c in row[1:])
    print(stem, [c["value"]["value"] for c in row], flush=True)
    assert cli("diff", name)["matched"] == 2
    cli("print", name, "--out", stem + ".pdf")

for mode in ["live", "batched"]:
    assert cli("skin", "validate", mode + ".json", "--workbook", mode + ".xlsx")["bindings_checked"] == 3
    run(mode, "enter", list("Milk\r"))
    run(mode, "escape", list("Milk\x1b"))
    run(mode, "undo", list("Milk\r"), undo=True)
    run(mode, "choose", ["\r", "\x1b[B", "\r"])
    run(mode, "initial", ["\r", "M"])
    run(mode, "paste", ["\x1b[200~Milk\x1b[201~", "\r"])
    run(mode, "grid", ["\x1b[C", "Milk", "\r"], grid=True)
