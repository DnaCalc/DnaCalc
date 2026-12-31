"""Pick the weights, press F4, fill the formula down and compare total shares."""
import json
import pexpect
import shutil
import subprocess

def cli(*args):
    return json.loads(subprocess.check_output(["dnacalc",*args,"--json"]))

right,down,left,up = ["\x1b["+key for key in "CBDA"]
extend,f4,enter = "\x1b[1;2B","\x1bOS","\r"
pick = [left,extend,extend]
for name, weights in [
    ("picked",pick + [f4]),
    ("typed",["B2:B4",f4]),
    ("absolute",["$B$2:$B$4"]),
    ("separate",["B2",f4,":B4",f4]),
    ("twice",pick + [f4]*2),
    ("three",pick + [f4]*3),
    ("four",pick + [f4]*4),
    ("none",pick),
]:
    path = name + ".xlsx"
    shutil.copyfile("freight.xlsx", path)
    with pexpect.spawn("dnacalc",["tui",path,"--locale","en-US"],
                       dimensions=(24,110), timeout=15, encoding="utf8") as terminal:
        terminal.expect_exact("F1 keys")
        for key in [right,right,down,"=$B$5*B2/SUM("] + weights + [
            ")",enter,up,extend,extend,"/","Fill Down",enter,"\x13"]:
            terminal.send(key)
        terminal.expect_exact("Saved")
        terminal.send("\x11")
        terminal.expect(pexpect.EOF)
    assert terminal.exitstatus == 0
    cells = cli("get",path,"C2","C3","C4","C5")["cells"]
    assert all(cell["value"] == cell["cached"] for cell in cells)
    print(name, [cell["formula"] for cell in cells],
          [cell["value"]["value"] for cell in cells], cli("diff",path)["matched"], flush=True)
    cli("print",path,"--out",name+".pdf")
