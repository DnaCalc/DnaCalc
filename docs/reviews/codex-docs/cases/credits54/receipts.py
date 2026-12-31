from dnacalc import Engine
from shutil import copyfile
import pexpect
import subprocess

def source(prefix, examples, name):
    with Engine() as engine:
        book = engine.new_workbook()
        book["A1:D1"] = [["Receipt", "Extract", "Charge", "Check"]]
        for row, amount in enumerate(["150", "200", "-65", "250", "-80", "50"], 2):
            book[f"A{row}"] = prefix + amount
            if row < examples + 2:
                book[f"B{row}"] = amount
            book[f"C{row}"] = f'=IF(B{row}="","Hold",VALUE(B{row}))'
            book[f"D{row}"] = f'=VALUE(RIGHT(A{row},LEN(A{row})-4))'
        book["A8"] = "Amount due"
        book["C8"] = '=IF(COUNT(C2:C7)=6,SUM(C2:C7),"Hold")'
        book["D8"] = "=SUM(D2:D7)"
        book.application.get("Range", "A1:D8").ColumnWidth = 16
        book.calculate(True)
        book.save(name + ".xlsx")

def fill(src, name, last_key=""):
    file = name + ".xlsx"
    copyfile(src + ".xlsx", file)
    with pexpect.spawn("dnacalc", ["tui", file], dimensions=(24, 128),
                       encoding="utf8", timeout=12) as term:
        term.expect_exact("F1 keys")
        for key in ["\x07", "B2:B7", "\r", "\x05", last_key, "\x13"]:
            if key:
                term.send(key)
        term.expect_exact("Saved")
        term.send("\x11")
        term.expect(pexpect.EOF)
    assert term.exitstatus == 0
    subprocess.run(["dnacalc","diff",file],check=True)
    subprocess.run(["dnacalc","print",file,"--out",name+".pdf"],check=True)
    with Engine() as engine:
        book = engine.open_workbook(file)
        print(name, book["B4"], book["B6"], book["C8:D8"], flush=True)

source("POS-", 2, "receipts")
source("POS_", 2, "underscore")
source("POS-", 3, "example")
fill("receipts", "filled")
fill("receipts", "escape", "\x1b")
fill("receipts", "undo", "\x1a")
fill("underscore", "control")
fill("example", "negative")
