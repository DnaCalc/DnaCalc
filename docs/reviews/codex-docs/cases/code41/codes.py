"""Read the clipboard text from a private terminal, then send it as bracketed paste."""
import base64
import json
import pexpect
import shutil
import subprocess

down, right, left = "\x1b[B", "\x1b[C", "\x1b[D"
def open_term(file):
    t = pexpect.spawn("dnacalc", ["tui", file], dimensions=(26, 126),
                      encoding="utf8", timeout=15)
    t.delaybeforesend = 0.13
    t.expect_exact("F1 keys")
    return t

def read_code():
    with open_term("source.xlsx") as t:
        t.send(down)
        t.send("\x03")
        t.expect(r"\x1b\]52;c;([A-Za-z0-9+/=]+)")
        code = base64.b64decode(t.match[1]).decode()
        t.send("\x11")
        t.expect(pexpect.EOF)
    assert t.exitstatus == 0
    return code

def show(file):
    def cli(*args):
        return json.loads(subprocess.check_output(["dnacalc", *args, "--json"]))
    cells = cli("get", file, "A2", "C2", "D2")["cells"]
    print(file, [cell.get("value") for cell in cells], cli("diff", file)["matched"], flush=True)
    cli("print", file, "--out", file + ".pdf")

show("source.xlsx")
for trial in ["padded", "general", "text", "typed", "internal", "apostrophe", "undo", "redo"]:
    path = trial + "-out.xlsx"
    src = trial if trial in ("general", "text") else "order"
    shutil.copyfile(src + ".xlsx", path)
    if trial == "typed":
        keys = ["'007", "\r"]
    elif trial == "internal":
        keys = [right * 4, "\x03", left * 4, "\x16", "\x1b"]
    else:
        data = "'007" if trial == "apostrophe" else read_code()
        print(trial, repr(data))
        keys = ["\x1b[200~" + data + "\x1b[201~"]
        if trial in ("undo", "redo"):
            keys.append("\x1a")
        if trial == "redo":
            keys.append("\x19")
    with open_term(path) as t:
        for key in [down] + keys + ["\x13"]:
            t.send(key)
        t.expect_exact("Saved")
        t.send("\x11")
        t.expect(pexpect.EOF)
    assert t.exitstatus == 0
    show(path)
