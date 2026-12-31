"""Transfer January's calculations to February using the catalogue command."""
from dnacalc import Engine
import json
import pexpect
import shutil
import subprocess

def cli(*args):
    return json.loads(subprocess.check_output(["dnacalc",*args,"--json"]))

for item in cli("skin","catalogue")["commands"]:
    if item["id"]=="classic.paste-formulas":
        print(item["does"])

def make(path,discount):
    with Engine() as e:
        book = e.new_workbook()
        book["A1:C6"] = [["Item","Jan","Feb"],["Units",3,4],["Price",150,200],
                         ["Goods",None,None],["Discount",discount,60],["Due",None,None]]
        book["B4"] = "=B2*B3"
        book["B6"] = "=B4-B5"
        book.application.get("Range","A1:C6").ColumnWidth = 14
        book.calculate(True)
        book.save(path)

make("months.xlsx",25)
make("no-discount.xlsx",None)
right,down,left,extend = "\x1b[C","\x1b[B","\x1b[D","\x1b[1;2B"
copy,esc,enter,undo = "\x03","\x1b","\r","\x1a"
formulas = ["/","Paste Formulas",enter]
block = [right,down]+[extend]*4+[copy,right]
each = [right]+[down]*3+[copy,right]+formulas+[esc,left,down,down,copy,right]+formulas+[esc]
for tag,keys in [
    ("together",block+formulas+[esc]),
    ("dialog",block+["\x1b\x16",down,enter,esc]),
    ("undo",block+formulas+[esc,undo]),
    ("redo",block+formulas+[esc,undo,"\x19"]),
    ("each",each),
    ("blank",block+formulas+[esc]),
    ("formats",block+["/","Paste Formulas and Number Formatting",enter,esc]),
]:
    path = tag+".xlsx"
    shutil.copyfile("no-discount.xlsx" if tag=="blank" else "months.xlsx",path)
    with pexpect.spawn("dnacalc",["tui",path,"--locale","en-US"],
                       dimensions=(27,120),encoding="utf8",timeout=12) as p:
        p.expect_exact("F1 keys")
        for k in keys+["\x13"]:
            p.send(k)
        p.expect_exact("Saved")
        p.send("\x11")
        p.expect(pexpect.EOF)
    assert p.exitstatus==0
    cells = cli("get",path,"C2","C3","C4","C5","C6")["cells"]
    assert all(c.get("cached")==c.get("value") for c in cells if "formula" in c)
    print(tag,[c.get("value",{}).get("value") for c in cells],
          [c.get("formula") for c in cells if "formula" in c],cli("diff",path)["matched"],flush=True)
    cli("print",path,"--out",tag+".pdf")
