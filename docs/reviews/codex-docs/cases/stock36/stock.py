"""Run in an empty folder with the 0.3.1 wheel, pexpect and dnacalc on PATH."""
from dnacalc import Engine
from xml.etree import ElementTree as ET
from zipfile import ZipFile
import json
import pexpect
import shutil
import subprocess

def cli(*args):
    return json.loads(subprocess.check_output(["dnacalc",*args,"--json"]))

def make(kind):
    with Engine() as engine:
        book = engine.new_workbook()
        book["A1:C4"] = [["Item","Ordered","Available"],["Red",3,6],["Blue",12,20],["Gold",14,30]]
        book["D1:E1"] = [["Left","Charge"]]
        for row in ("2","3","4"):
            book["D"+row] = "=C"+row+"-B"+row
            book["E"+row] = "=B"+row+"*75"
        book["A5"] = "Total"
        book["E5"] = "=SUM(E2:E4)"
        app = book.application
        app.get("Range","A1:E11").ColumnWidth = 14
        rule = app.get("Range","B2:B4").Validation
        if kind == "stock":
            rule.call("Add",1,1,8,"=C2")
        else:
            rule.call("Add",7,1,1,"=B2<=C2")
        book.calculate(True)
        book.save(kind+".xlsx")

def layout(kind, transpose):
    file = kind + ("-across" if transpose else "-down") + ".xlsx"
    shutil.copyfile(kind+".xlsx",file)
    with pexpect.spawn("dnacalc",["tui",file,"--locale","en-US"],dimensions=(26,126),
                       encoding="utf8",timeout=20) as term:
        term.expect_exact("F1 keys")
        for key in ["\x1b[1;2C"*4,"\x1b[1;2B"*4,"\x03","\x1b[1;5H","\x1b[B"*6]:
            term.send(key)
        for key in (["/","Paste Transpose","\r"] if transpose else ["\x16"]):
            term.send(key)
        term.send("\x1b")
        term.send("\x13")
        term.expect_exact("Saved")
        term.send("\x11")
        term.expect(pexpect.EOF)
    assert term.exitstatus == 0
    with ZipFile(file) as z:
        page = ET.fromstring(z.read("xl/worksheets/sheet1.xml"))
        print(file,[(r.get("sqref"),r.findtext("{*}formula1")) for r in page.findall(".//{*}dataValidation")])
    return file

def enter(file, cell, count):
    out = file[:-5]+"-"+cell+"-"+count+".xlsx"
    result = subprocess.run(["dnacalc","set",file,cell,count,"--out",out],capture_output=True,text=True)
    if result.returncode:
        assert "style: Stop" in result.stderr, result.stderr
        print(file,cell,count,"Stop")
        return
    keys = ["B8","C8","B9","B10","E11"] if "across" in file else ["B8","C8","D8","E11"]
    cells = cli("get",out,*keys)["cells"]
    print(out,[c["value"]["value"] for c in cells],cli("diff",out)["matched"])
    cli("print",out,"--out",out+".pdf")

for kind in ("stock","custom"):
    make(kind)
    for transpose in (False,True):
        file = layout(kind,transpose)
        for cell,count in [("B8","10"),("B8","6"),("C8" if transpose else "B9","16")]:
            enter(file,cell,count)
