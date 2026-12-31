"""Two plain text receipts. No desktop clipboard. Use pexpect and dnacalc on PATH."""
import json
import pexpect
import shutil
import subprocess
import time

right, down, escape = b"\x1b[C", b"\x1b[B", b"\x1b"
def cli(*args):
    return json.loads(subprocess.check_output(["dnacalc", *args, "--json"]))

def run(mode):
    path = mode + ".xlsx"
    shutil.copyfile("invoice.xlsx", path)
    p = pexpect.spawn("dnacalc", ["tui", path], dimensions=(26,126), timeout=10)
    def send(keys):
        p.send(keys)
        time.sleep(.19)
    def paste(text):
        send(b"\x1b[200~" + text + b"\x1b[201~")
    try:
        p.expect_exact(b"F1 keys")
        send(right + down)
        if mode != "fresh":
            send(b"\x03")
            p.expect_exact(b"\x1b]52;c;MTUw\x1b")  # 150 sent by the grid
        send(right)
        if mode == "pair":
            paste(b"149\n150")
        else:
            paste(b"149")
            if mode == "clear":
                send(escape)
            send(down)
            paste(b"150")
        send(escape)
        if mode in ("undo","redo"):
            send(b"\x1a")
        if mode == "redo":
            send(b"\x19")
        send(b"\x13")
        p.expect_exact(b"Saved")
        send(b"\x11")
        p.expect(pexpect.EOF)
    finally:
        p.close(force=True)
    assert p.exitstatus == 0
    cells = cli("get", path, "C2", "C3", "C4", "D4")["cells"]
    print(mode, [(c.get("formula"), c.get("value")) for c in cells])
    print(cli("diff", path)["matched"], cli("print", path, "--out", mode + ".pdf")["pages"])
    cli("set", path, "A3", "7", "--out", mode+"-7.xlsx")
    print("seven units", cli("get", mode+"-7.xlsx", "C3", "D4")["cells"])

for mode in ("two","clear","pair","fresh","undo","redo"):
    run(mode)
