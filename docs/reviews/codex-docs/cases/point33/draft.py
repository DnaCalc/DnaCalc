"""Point at an invoice price across a hidden draft and fill the other lines."""
import json
import shutil
import subprocess
import pexpect
from dnacalc import Engine

def cli(*args):
    return json.loads(subprocess.check_output(["dnacalc",*args,"--json"]))

def make(path, across):
    rows = [["Units","Price","Draft","Bill"],[3,150,150,None],
            [4,200,140,None],[2,65,20,None],["Total",None,None,None]]
    with Engine() as e:
        book = e.new_workbook()
        book.application.get("Range","A1:E5").ColumnWidth = 14
        if across:
            book["A1:E4"] = [list(x) for x in zip(*rows)]
            book["E4"] = "=SUM(B4:D4)"
            book.application.get("Range","A3").EntireRow.Hidden = True
        else:
            book["A1:D5"] = rows
            book["D5"] = "=SUM(D2:D4)"
            book.application.get("Range","C1").EntireColumn.Hidden = True
        book.calculate(True)
        book.save(path)

right,down,left,up = ["\x1b["+k for k in "CBDA"]
sd,sr = "\x1b[1;2B","\x1b[1;2C"
for across in (False,True):
    title = "row" if across else "column"
    original = title+".xlsx"
    make(original,across)
    if across:
        start,arrow,fill = [down,down,right],up,[sr,sr,"\x12"]
        price,units,targets = "B2","B1",["B4","C4","D4","E4"]
    else:
        start,arrow,fill = [right,right,down],left,[sd,sd,"\x04"]
        price,units,targets = "B2","A2",["D2","D3","D4","D5"]
    for route,keys in [("point",[arrow]),("type",[price]),("two",[arrow,arrow])]:
        name = title+"-"+route
        path = name+".xlsx"
        shutil.copyfile(original,path)
        with pexpect.spawn("dnacalc",["tui",path,"--locale","en-US"],
                           dimensions=(24,110),encoding="utf8",timeout=12) as p:
            p.expect_exact("F1 keys")
            for k in start+[arrow]+[down if across else right]+["="]+keys+["*"+units,"\r",up]+fill+["\x13"]:
                p.send(k)
            p.expect_exact("Saved")
            p.send("\x11")
            p.expect(pexpect.EOF)
        assert p.exitstatus == 0
        cells = cli("get",path,*targets)["cells"]
        assert all(x["value"]==x["cached"] for x in cells)
        print(name,[x["formula"] for x in cells],[x["cached"]["value"] for x in cells],
              cli("diff",path)["matched"],flush=True)
        cli("print",path,"--out",name+".pdf")
