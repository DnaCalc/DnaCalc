"""Apply each command in the released terminal, then inspect the saved file."""
import json
import pexpect
import shutil
import subprocess
from zipfile import ZipFile
from xml.etree import ElementTree

down = "\x1b[B"
extend = "\x1b[1;2B"

def palette(name):
    return ["/", name, "\r"]

pick = palette("Filter by Selected Cell's Value")
more = palette("Increase Decimal")
refresh = palette("Reapply Filter")
clear = palette("Clear Filter")

def cli(*args):
    return json.loads(subprocess.check_output(["dnacalc",*args,"--json"]))

def edit(kind, src, tag, keys):
    book = kind + "-" + tag + ".xlsx"
    shutil.copyfile(src,book)
    with pexpect.spawn("dnacalc", ["tui",book,"--locale","en-US"],
                       dimensions=(24,116), timeout=15, encoding="utf8") as p:
        p.expect_exact("F1 keys")
        for key in keys + ["\x13"]:
            p.send(key)
        p.expect_exact("Saved")
        p.send("\x11")
        p.expect(pexpect.EOF)
    assert p.exitstatus == 0
    cells = cli("get",book,"A2","A5","B6","B7","B8")["cells"]
    values = [c["value"]["value"] for c in cells]
    assert all(c["value"] == c["cached"] for c in cells[2:])
    with ZipFile(book) as z:
        sheet = ElementTree.fromstring(z.read("xl/worksheets/sheet1.xml"))
        hidden = [r.get("r") for r in sheet.findall('.//{*}row[@hidden="1"]')]
        owner = sheet if kind=="sales" else ElementTree.fromstring(z.read(next(n for n in z.namelist() if n.startswith("xl/tables/") and n.endswith(".xml"))))
        selected = [f.get("val") for f in owner.findall(".//{*}filter")]
    print(book, values, hidden, selected, cli("diff",book)["matched"], flush=True)
    cli("print",book,"--out",book+".pdf")
    return book

for kind in ("sales","table"):
    source = kind + ".xlsx"
    both = edit(kind,source,"both",[down]+pick)
    edit(kind,both,"same",refresh)
    edit(kind,source,"first",[down]+more+pick)
    edit(kind,source,"last",[down]+more+[down]*3+pick)
    one = edit(kind,both,"one",[down]+more)
    edit(kind,one,"partial",refresh)
    all_rows = edit(kind,both,"all",[down,extend]+more)
    edit(kind,all_rows,"none",refresh)
    edit(kind,all_rows,"reset",clear+[down]+pick)
    edit(kind,all_rows,"undo",refresh+["\x1a"])
