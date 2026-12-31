"""Compare the guide's range example, a single cell and keyboard fills."""
from dnacalc import Engine
import pexpect
import subprocess
import json

def cli(*args):
    return json.loads(subprocess.check_output(["dnacalc",*args,"--json"]))

right,down,left,up = ["\x1b["+key for key in "CBDA"]
sd,sr,f4,enter = "\x1b[1;2B","\x1b[1;2C","\x1bOS","\r"
def edit(path,keys):
    with pexpect.spawn("dnacalc", ["tui",path,"--locale","en-US"],
                       dimensions=(24,110), timeout=15, encoding="utf8") as terminal:
        terminal.expect_exact("F1 keys")
        for key in keys+["\x13"]:
            terminal.send(key)
        terminal.expect_exact("Saved")
        terminal.send("\x11")
        terminal.expect(pexpect.EOF)
    assert terminal.exitstatus == 0
    cli("print",path,"--out",path+".pdf")
    return cli("diff",path)["matched"]

for kind,keys in [("range",["=SUM(",left,sd,f4,")"]),("one",["=",left,f4])]:
    path = kind + ".xlsx"
    with Engine() as e:
        b = e.new_workbook()
        b["A1:A2"] = [100,200]
        b.save(path)
    count = edit(path,[right]+keys+[enter])
    print(kind,cli("get",path,"B1")["cells"][0],count,flush=True)

for horizontal in [False,True]:
    for pick in [True,False]:
        path = ("across" if horizontal else "down") + ("-pick" if pick else "-fixed") + ".xlsx"
        with Engine() as e:
            b = e.open_workbook("freight.xlsx")
            if horizontal:
                data = b["A1:C5"]
                b["A1:E5"] = [[None]*5 for _ in range(5)]
                b["A1:E3"] = [list(row) for row in zip(*data)]
                b["E3"] = "=SUM(B3:D3)"
                b.application.get("Range","A1:E3").ColumnWidth = 16
            b.save(path)
        if horizontal:
            selection = [up,sr,sr,f4] if pick else ["$B$2:$D$2"]
            keys = [right,down,down,"=$E$2*B2/SUM("] + selection + [")",enter,up,sr,sr,"\x12"]
            refs = ["B3","C3","D3","E3"]
        else:
            selection = [left,sd,sd,f4] if pick else ["$B$2:$B$4"]
            keys = [right,right,down,"=$B$5*B2/SUM("] + selection + [")",enter,up,sd,sd,"\x04"]
            refs = ["C2","C3","C4","C5"]
        count = edit(path,keys)
        print(path,[(row.get("formula"),row["value"]) for row in cli("get",path,*refs)["cells"]],count,flush=True)
