"""Private terminals only. Run with hours.xlsx and invoice.xlsx beside this script."""
import base64
import json
import pexpect
import shutil
import subprocess

right, down, left = "\x1b[C", "\x1b[B", "\x1b[D"
extend_right, extend_down = "\x1b[1;2C", "\x1b[1;2B"
copy, save, quit_key = "\x03", "\x13", "\x11"

def start(path):
    p = pexpect.spawn("dnacalc", ["tui", path], dimensions=(24, 120),
                      encoding="utf8", timeout=10)
    p.expect_exact("F1 keys")
    return p

def read_copy(p, keys):
    p.send(keys)
    p.send(copy)
    p.expect(r"\x1b\]52;c;([A-Za-z0-9+/=]+)")
    return base64.b64decode(p.match[1]).decode()

for name, col in [("last", 1), ("labels", 0), ("zero", 2), ("middle", 3),
                  ("first", 4), ("internal", 3), ("undo", 1), ("redo", 1)]:
    path = name + ".xlsx"
    shutil.copyfile("invoice.xlsx", path)
    if name != "internal":
        with start("hours.xlsx") as src:
            keys = right * col + down + extend_down * 2
            data = read_copy(src, keys + (extend_right if col == 0 else ""))
            src.send(quit_key)
            src.expect(pexpect.EOF)
        assert src.exitstatus == 0
    with start(path) as dst:
        if name == "internal":
            data = read_copy(dst, right * 3 + down + extend_down * 2)
            dst.send(left * 2)
            dst.send("\x16")
        else:
            dst.send((right if col else "") + down)
            dst.send("\x1b[200~" + data + "\x1b[201~")
        if name in ("undo", "redo"):
            dst.send("\x1a")
        if name == "redo":
            dst.send("\x19")
        dst.send(save)
        dst.expect_exact("Saved")
        dst.send(quit_key)
        dst.expect(pexpect.EOF)
    assert dst.exitstatus == 0
    cells = json.loads(subprocess.check_output(["dnacalc", "get", path, "B2", "B3",
                       "B4", "B5", "C5", "--json"]))["cells"]
    print(name, repr(data), [c.get("value", {}).get("value") for c in cells], flush=True)
    subprocess.run(["dnacalc","diff",path], stdout=subprocess.DEVNULL, check=True)
    subprocess.run(["dnacalc","print",path,"--out",name+".pdf"],
                   stdout=subprocess.DEVNULL, check=True)
