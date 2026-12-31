"""Transfer one item between private terminals. No desktop clipboard access."""
import base64
import json
import pexpect
import shutil
import subprocess

def cli(*args):
    return json.loads(subprocess.check_output(["dnacalc", *args, "--json"]))

def terminal(path, app=False):
    term = pexpect.spawn("dnacalc", ["tui", path] + (["--app"] if app else []),
                         dimensions=(26, 126), timeout=12, encoding="utf8")
    term.delaybeforesend = 0.12
    return term

def copy(address):
    with terminal("live.xlsx") as term:
        term.expect_exact("F1 keys")
        term.send("\x07" + address + "\r")
        term.send("\x03")
        term.expect(r"\x1b\]52;c;([A-Za-z0-9+/=]+)[\x07\x1b]")
        text = base64.b64decode(term.match[1]).decode()
        term.send("\x11")
        term.expect(pexpect.EOF)
    assert term.exitstatus == 0
    print(address, repr(text), flush=True)
    return text

def transfer(mode, tag, text, app=True, typed=False):
    path = mode + "-" + tag + ".xlsx"
    shutil.copyfile(mode + ".xlsx", path)
    with terminal(path, app) as term:
        term.expect_exact("Tab next" if app else "F1 keys")
        if not app:
            term.send("\x1b[C")
        term.send(text if typed else "\x1b[200~" + text + "\x1b[201~")
        if app:
            term.send("\r")
            if mode == "batched":
                term.send("\x1b[F")
                term.send("\x1b[Z")
                term.send("\r")
        term.send("\x13")
        term.expect_exact("Saved")
        term.send("\x11")
        term.expect(pexpect.EOF)
    assert term.exitstatus == 0
    row = cli("get", path, "B1", "B3", "B4")["cells"]
    print(path, [cell["value"]["value"] for cell in row], cli("diff", path)["matched"], flush=True)
    cli("print", path, "--out", path[:-5] + ".pdf")

inch = copy("D2")
metric = copy("D3")
for mode in ("live", "batched"):
    assert cli("skin", "validate", mode + ".json", "--workbook", mode + ".xlsx")["bindings_checked"] == 3
    transfer(mode, "paste", inch)
    transfer(mode, "grid", inch, app=False)
    transfer(mode, "type", 'Pipe 2"', typed=True)
    transfer(mode, "metric", metric)
