"""Use only the text emitted in private terminals. Start beside pay.xlsx and elapsed.xlsx."""
import base64
import json
import pexpect
import shutil
import subprocess
from pathlib import Path

def cli(*args):
    return json.loads(subprocess.check_output(["dnacalc", *args, "--json"]))

def terminal(path):
    child = pexpect.spawn("dnacalc", ["tui", path], dimensions=(24, 120),
                          encoding="utf8", timeout=15)
    child.expect_exact("F1 keys")
    return child

def read(path):
    result = cli("get", path, "B2", "B3", "B4", "C4")["cells"]
    assert all(c["cached"] == c["value"] for c in result[2:])
    assert cli("diff", path)["matched"] == 4
    cli("print", path, "--out", path[:-5] + ".pdf")
    return [c["value"]["value"] for c in result]

for tag, template, suffix in [
        ("precise", "pay", ".000"), ("whole", "pay", ""),
        ("hours", "elapsed", ".000"), ("fraction", "pay", ".500"),
        ("exact", "elapsed", ".500")]:
    original = tag + ".xlsx"
    target = tag + "-copy.xlsx"
    assert not Path(target).exists()
    cli("set", template + ".xlsx", "B2", "08:30:00" + suffix,
        "B3", "10:30:00" + suffix, "--out", original)
    with terminal(original) as source:
        source.send("\x1b[C\x1b[B\x1b[1;2B")
        source.send("\x03")
        source.expect(r"\x1b\]52;c;([A-Za-z0-9+/=]+)")
        data = base64.b64decode(source.match[1]).decode()
        source.send("\x11")
        source.expect(pexpect.EOF)
    assert source.exitstatus == 0
    shutil.copyfile("pay.xlsx", target)
    with terminal(target) as dest:
        dest.send("\x1b[C\x1b[B")
        dest.send("\x1b[200~" + data + "\x1b[201~")
        dest.send("\x13")
        dest.expect_exact("Saved")
        dest.send("\x11")
        dest.expect(pexpect.EOF)
    assert dest.exitstatus == 0
    print(tag, read(original), repr(data), read(target), flush=True)
