"""Check printed invoices after sorting a filtered list, then selecting South."""
from xml.etree import ElementTree as ET
from zipfile import ZipFile
import json
import pexpect
import shutil
import subprocess

def go(address):
    return ["\x07", address, "\r"]

def command(label):
    return ["/", label, "\r"]

def examine(name):
    path = name + ".xlsx"
    with ZipFile(path) as z:
        sheet = ET.fromstring(z.read("xl/worksheets/sheet1.xml"))
        assert sheet.find("{*}autoFilter").get("ref").replace("$", "") == "A5:C9"
        hidden = [e.get("r") for e in sheet.findall(".//{*}row") if e.get("hidden") == "1"]
        filters = [e.get("val") for e in sheet.findall(".//{*}filter") + sheet.findall(".//{*}customFilter")]
    def cli(*args):
        return json.loads(subprocess.check_output(["dnacalc", *args, "--json"]))
    rows = cli("get", path, "B3", "E2", "F2", "A6", "A10", "A11")["cells"]
    print(name, filters, "hidden", hidden, [(c.get("formula"), c.get("value",{}).get("value")) for c in rows], flush=True)
    assert cli("diff", path)["matched"] == 4
    cli("print", path, "--out", name + ".pdf")

def edit(source, name, keys):
    path = name + ".xlsx"
    shutil.copyfile(source + ".xlsx", path)
    with pexpect.spawn("dnacalc", ["tui", path, "--locale", "en-US"], dimensions=(26, 126),
                       encoding="utf8", timeout=20) as term:
        term.expect_exact("F1 keys")
        for key in keys + ["\x13"]:
            term.send(key)
        term.expect_exact("Saved")
        term.send("\x11")
        term.expect(pexpect.EOF)
    assert term.exitstatus == 0
    examine(name)

switch = go("C5") + command("Clear Filter") + go("C7") + command("Filter by Selected Cell's Value")
for source in ("invoice", "gap"):
    examine(source)
    edit(source, source + "-south", switch)

for name, source, ref, after in [
    ("one", "invoice", "A6", []),
    ("range", "invoice", "A5:C9", []),
    ("space", "gap", "A6", []),
    ("undo", "invoice", "A6", ["\x1a"]),
    ("redo", "invoice", "A6", ["\x1a", "\x19"]),
    ("again", "invoice", "A6", go("C5") + command("Reapply Filter")),
]:
    edit(source, name, go(ref) + command("Sort Descending") + ["\r"] + after)
    edit(name, name + "-south", switch)
