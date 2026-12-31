"""Run beside invoice.xlsx with pexpect and dnacalc on PATH. No desktop clipboard."""
import base64
import json
import pexpect
import shutil
import subprocess
import time

right, down, escape = b"\x1b[C", b"\x1b[B", b"\x1b"
copy, cut = b"\x03", b"\x18"
def cli(*args):
    return json.loads(subprocess.check_output(["dnacalc", *args, "--json"]))

def run(mode, first, receipt, clear=False):
    path = mode + ".xlsx"
    shutil.copyfile("invoice.xlsx", path)
    p = pexpect.spawn("dnacalc", ["tui", path], dimensions=(26, 126), timeout=10)
    try:
        p.expect_exact(b"F1 keys")
        p.send(right + down)
        if first:
            p.send(first)
            p.expect(rb"\x1b\]52;c;([A-Za-z0-9+/=]+)\x1b")
            assert base64.b64decode(p.match[1]) == b"150"
        if clear:
            p.send(escape)
            time.sleep(.2)
        p.send(right + down)
        time.sleep(.2)
        p.send(b"\x1b[200~" + receipt + b"\x1b[201~")
        time.sleep(.3)
        p.send(escape)
        time.sleep(.2)
        p.send(b"\x13")
        p.expect_exact(b"Saved")
        p.send(b"\x11")
        p.expect(pexpect.EOF)
    finally:
        p.close(force=True)
    assert p.exitstatus == 0
    cells = cli("get", path, "B2", "C3", "D3", "D4")["cells"]
    print(mode, repr(receipt), [(c.get("formula"), c.get("value")) for c in cells])
    print(cli("diff", path)["matched"], cli("print", path, "--out", mode+".pdf")["pages"])

run("same", copy, b"150")
run("line", copy, b"150\n")
run("clear", copy, b"150", True)
run("other", copy, b"149")
run("clean", None, b"150")
run("cut", cut, b"150")
run("cancel", cut, b"150", True)
