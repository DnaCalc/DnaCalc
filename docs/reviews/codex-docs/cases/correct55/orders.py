"""Order correction with the released wheel, Linux CLI and pexpect."""
from dnacalc import Engine
from pathlib import Path
import json
import pexpect
import re
import shutil
import subprocess

def cli(*args):
    return json.loads(subprocess.check_output(["dnacalc",*args,"--json"]))

def orders():
    with Engine() as e:
        b=e.new_workbook()
        b["A1:C4"]=[["Item","Ordered","On hand"],["Red",3,6],["Blue",1,3],["Gold",3,7]]
        b["D1:E1"]=[["Left","Charge"]]
        for r in "234":
            b["D"+r]="=C"+r+"-B"+r
            b["E"+r]="=B"+r+"*75"
        b["A5"]="Total"
        b["B5"]="=SUM(B2:B4)"
        b["E5"]="=SUM(E2:E4)"
        app=b.application
        app.get("Range","A1:E5").ColumnWidth=14
        app.get("Range","B2:B4").Validation.call("Add",1,1,8,"=C2")
        b.calculate(True)
        b.save("orders.xlsx")

def session(name,keys):
    f=name+".xlsx"
    shutil.copyfile("orders.xlsx",f)
    with pexpect.spawn("dnacalc",["tui",f,"--locale","en-US"],dimensions=(26,126),
                       timeout=10,encoding="utf8") as p:
        p.expect_exact("F1 keys")
        for k in ["\x1b[C","\x1b[B","\x1b[1;2B"*2]+keys+["\x1b","\x1b","\x13"]:
            p.send(k)
        p.expect_exact("Saved")
        body=p.before
        p.send("\x11")
        p.expect(pexpect.EOF)
    assert p.exitstatus==0
    plain=re.sub(r"\x1b\[[0-9;?]*[A-Za-z]","",body)
    print(name," ".join(plain.split())[-230:])
    check(f)

def check(f):
    cells=cli("get",f,"B2","B3","B4","E5")["cells"]
    print(f,[c["value"]["value"] for c in cells],cli("diff",f)["matched"])
    cli("print",f,"--out",f+".pdf")

if __name__=="__main__":
    orders()
    session("shortcut",["\x08"])
    session("palette",["/","Replace"])
    session("all",["/","Replace All"])
    session("fill",["5","\x1b[13;5u"])
    session("allowed",["3","\x1b[13;5u"])
    cli("set","orders.xlsx","B2","5","B4","5","--out","changed.xlsx")
    check("changed.xlsx")
    result=subprocess.run(["dnacalc","set","orders.xlsx","B2","5","B3","5","B4","5",
                           "--out","over.xlsx"],capture_output=True,text=True)
    assert result.returncode and "style: Stop" in result.stderr and not Path("over.xlsx").exists()
