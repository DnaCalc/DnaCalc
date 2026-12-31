"""Compare confirming the initial highlight, cancelling, and selecting Milk."""
import json
import pexpect
import shutil
import subprocess

def cli(*args):
    return json.loads(subprocess.check_output(["dnacalc", *args, "--json"]))

def bill(path):
    cells = cli("get", path, "A2", "D2")["cells"]
    assert cells[1]["cached"] == cells[1]["value"]
    return [c["value"]["value"] for c in cells]

for name, word in [("lower", "milk"), ("initial", "Milk"), ("upper", "MILK")]:
    original = name + ".xlsx"
    cli("set", "shop.xlsx", "A2", word, "--out", original)
    assert cli("skin", "validate", "order.json", "--workbook", original)["bindings_checked"] == 2
    print("Before", bill(original))
    for action, keys in [("confirm", ["\r"]), ("cancel", ["\x1b"]), ("down", ["\x1b[B", "\r"])]:
        tag = name + "-" + action
        path = tag + ".xlsx"
        shutil.copyfile(original, path)
        with pexpect.spawn("dnacalc", ["tui", path, "--app"], dimensions=(26, 126),
                           timeout=12, encoding="utf8") as term:
            term.expect_exact("Tab next")
            term.send("\r")
            term.expect(r"\x1b\[7m(Bread|Milk)")
            highlight = term.match[1]
            term.delaybeforesend = 0.18
            for key in keys:
                term.send(key)
            term.send("\x13")
            term.expect("Saved")
            term.send("\x11")
            term.expect(pexpect.EOF)
        assert term.exitstatus == 0
        print(tag, "highlighted", highlight, "saved", bill(path), flush=True)
        assert cli("diff", path)["matched"] == 2
        cli("print", path, "--out", tag + ".pdf")
