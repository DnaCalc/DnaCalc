"""Run with Python 3, pexpect and the Linux CLI beside batched.xlsx and live.xlsx."""
import json
import re
import shutil
import subprocess
import pexpect

def cli(*args):
    return json.loads(subprocess.check_output(["dnacalc", *args, "--json"]))

choose_second = ["\r", "\x1b[B", "\r"]
for mode in ["live", "batched"]:
    source = mode + ".xlsx"
    assert cli("skin", "validate", mode + ".json", "--workbook", source)["bindings_checked"] == 4
    order = mode + "-order.xlsx"
    shutil.copyfile(source, order)
    keys = choose_second + ["\t"] + choose_second
    if mode == "batched":
        keys += ["\t", "\r"]
    with pexpect.spawn("dnacalc", ["tui", order, "--app"], encoding="utf8",
                       dimensions=(26, 126), timeout=10) as t:
        t.expect("Tab next")
        t.delaybeforesend = 0.16
        for key in keys:
            t.send(key)
        t.send("\x13")
        t.expect("Saved")
        screen = re.sub(r"\x1b\[[0-9;?<>:]*[a-zA-Z]", "", t.before)
        print(mode, re.findall("Choose|Tea|Milk|Rice|Beans|Invalid", screen))
        t.send("\x11")
        t.expect(pexpect.EOF)
    assert t.exitstatus == 0
    subprocess.run(["dnacalc", "get", order, "A2", "B2", "D2", "H2"], check=True)
    print(cli("diff", order)["matched"], "formulas matched")
    cli("print", order, "--out", mode + ".pdf")
