"""Press Enter twice on the start. Compare with controls on separate fresh copies."""
import json
import pexpect
import shutil
import subprocess
from pathlib import Path

def cli(*args):
    return json.loads(subprocess.check_output(["dnacalc", *args, "--json"]))

def check(name):
    path = name + ".xlsx"
    cells = cli("get", path, "B2", "B3", "B4", "B6")["cells"]
    assert all(c["value"] == c["cached"] for c in cells[2:])
    print(name, [c["value"]["value"] for c in cells], flush=True)
    assert cli("diff", path)["matched"] == 2
    cli("print", path, "--out", name + ".pdf")

check("hire")
apply = ["\x1b[F", "\x1b[Z", "\r"]
for name, keys in [
        ("confirm", ["\r", "\r"]), ("cancel", ["\r", "\x1b"]),
        ("undo", ["\r", "\r", "\x1a"]), ("retype", ["12/24/2026 08:00", "\r"]),
        ("grid", ["\x1b[C", "\x1b[B", "\x1bOQ", "\r"]),
        ("applied", ["\r", "\r"] + apply)]:
    path = name + ".xlsx"
    assert not Path(path).exists()
    shutil.copyfile("batch.xlsx" if name == "applied" else "hire.xlsx", path)
    options = [] if name == "grid" else ["--app"]
    with pexpect.spawn("dnacalc", ["tui", path, *options], dimensions=(26, 126),
                       encoding="utf8", timeout=12) as p:
        p.expect_exact("F1 keys")
        p.delaybeforesend = 0.15
        for key in keys:
            p.send(key)
        p.send("\x13")
        p.expect_exact("Saved")
        p.send("\x11")
        p.expect(pexpect.EOF)
    assert p.exitstatus == 0
    check(name)
