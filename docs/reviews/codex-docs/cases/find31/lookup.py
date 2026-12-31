"""Drive the released CLI in separate private terminals."""
import io
import json
import pexpect
import shutil
import subprocess
from xml.etree import ElementTree
from zipfile import ZipFile

right, down, extend, visible = "\x1b[C", "\x1b[B", "\x1b[1;2B", "\x1b;"
first = [right, down]
narrow = first + [extend, visible]
find = ["\x06", "410", "\r"]
again = ["/", "Find Next", "\r"]
routes = {
    "search": narrow + find + [right],
    "next": narrow + find + again + [right],
    "arrow": first + [down, right],
    "single": first + find + [right],
    "amount": first + [right, extend, visible, "\x06", "200", "\r"],
    "undo": narrow + find + [right],
}

def cli(*args):
    return json.loads(subprocess.check_output(["dnacalc", *args, "--json"]))

for kind in ("filter", "table", "unfiltered"):
    for route, keys in routes.items():
        if kind == "unfiltered" and route != "single":
            continue
        book = kind + "-" + route + ".xlsx"
        shutil.copyfile(kind + ".xlsx", book)
        log = io.StringIO()
        with pexpect.spawn("dnacalc", ["tui",book], dimensions=(26,126),
                           encoding="utf8", timeout=15) as p:
            p.logfile_read = log
            p.expect_exact("F1 keys")
            for key in keys + ["175","\r"]:
                p.send(key)
            if route == "undo":
                p.send("\x1a")
            p.send("\x13")
            p.expect_exact("Saved")
            p.send("\x11")
            p.expect(pexpect.EOF)
        assert p.exitstatus == 0
        cells = cli("get",book,"C3","C4","C5","E2","F2")["cells"]
        values = [cell["value"]["value"] for cell in cells]
        with ZipFile(book) as z:
            root = ElementTree.fromstring(z.read("xl/worksheets/sheet1.xml"))
            hidden = root.find('.//{*}row[@r="3"]').get("hidden") == "1"
        print(book, hidden, values, cli("diff",book)["matched"], flush=True)
        cli("print",book,"--out",book+".pdf")
