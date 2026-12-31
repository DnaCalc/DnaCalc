"""Make a live invoice from the current prices, inserting one column before, during or after linking."""
from dnacalc import Engine, Missing
import shutil
import pexpect
import json
import subprocess

def cli(*args):
    return json.loads(subprocess.check_output(["dnacalc",*args,"--json"]))

with Engine() as e:
    book = e.new_workbook()
    sheet = book.application.ActiveSheet
    sheet.Name = "Q2 Data"
    book["A1:C4"] = [["Item","Old","Current"],["Red",120,150],["Blue",150,200],["Gold",50,65]]
    sheet.get("Range","A1:D5").ColumnWidth = 14
    bill = book.application.ActiveWorkbook.Worksheets.call("Add",Missing,sheet)
    bill.Name = "Bill"
    book["Bill!A1:C5"] = [["Item","Price","Due"],["Red",None,None],["Blue",None,None],
                          ["Gold",None,None],["Total",None,None]]
    for i,n in enumerate([3,4,2],2):
        book["Bill!C"+str(i)] = "=B"+str(i)+"*"+str(n)
    book["Bill!C5"] = "=SUM(C2:C4)"
    bill.get("Range","A1:C5").ColumnWidth = 14
    sheet.call("Activate")
    book.calculate(True)
    book.save("prices.xlsx")

right,down,left = ["\x1b["+k for k in "CBD"]
extend,home = "\x1b[1;2B","\x1b[1;5H"
next_sheet,previous_sheet = "\x1b[6;5~","\x1b[5;5~"
esc,copy,undo,redo = "\x1b","\x03","\x1a","\x19"
insert = ["/","Insert Sheet Columns","\r"]
link = [next_sheet,right,down,"/","Paste Link","\r",esc]
take = [right,right,down,extend,extend,copy]
change = [left]+insert
for tag,keys in [
    ("during",take+change+link),
    ("before",[right]+insert+[home,right]+take+link),
    ("after",take+link+[previous_sheet,home,right]+insert),
    ("values",take+change+[next_sheet,right,down,"/","Paste Values","\r",esc]),
    ("undo",take+change+[undo]+link),
    ("redo",take+change+[undo,redo]+link)
]:
    path = tag+".xlsx"
    shutil.copyfile("prices.xlsx",path)
    with pexpect.spawn("dnacalc",["tui",path,"--locale","en-US"],dimensions=(24,110),
                       encoding="utf8",timeout=12) as term:
        term.expect_exact("F1 keys")
        for key in keys+["\x13"]:
            term.send(key)
        term.expect_exact("Saved")
        term.send("\x11")
        term.expect(pexpect.EOF)
    assert term.exitstatus == 0
    updated = tag+"-new.xlsx"
    cli("set",path,"'Q2 Data'!"+("C" if tag=="undo" else "D")+"2","175","--out",updated)
    for file in (path,updated):
        cells = cli("get",file,"'Q2 Data'!C1","'Q2 Data'!D1","Bill!B2","Bill!B3","Bill!B4","Bill!C5")["cells"]
        assert all(c.get("cached")==c.get("value") for c in cells if "formula" in c)
        print(file,[x.get("value",{}).get("value") for x in cells],
              cells[2].get("formula"),cli("diff",file)["matched"],flush=True)
        cli("print",file,"--out",file+".pdf")
