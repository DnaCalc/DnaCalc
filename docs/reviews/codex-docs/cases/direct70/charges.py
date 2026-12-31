"""Use beside sales.xlsx with Python 3, pexpect and the released CLI on PATH."""
import pexpect
import shutil
from zipfile import ZipFile
from xml.etree import ElementTree as ET

def go(address):
    return ["\x07", address, "\r"]

def command(label):
    return ["/", label, "\r"]

for name, keys in [
    ("down", go("B2") + ["\x1b[1;2B"] * 2),
    ("up", go("B4") + ["\x1b[1;2A"] * 2),
    ("go", go("B2:B4")),
    ("next", go("B2:B4") + ["\t"]),
    ("first", go("B2")),
    ("last", go("B4")),
]:
    for level in ("Direct", "All"):
        target = name + level + ".xlsx"
        shutil.copyfile("sales.xlsx", target)
        with pexpect.spawn("dnacalc", ["tui",target,"--locale","en-US"],
                           dimensions=(26,126), timeout=15, encoding="utf8") as t:
            t.delaybeforesend = .06
            t.expect_exact("F1 keys")
            for key in keys + command("Select " + level + " Dependents") + ["\x02","\x13"]:
                t.send(key)
            t.expect_exact("Saved")
            t.send("\x11")
            t.expect(pexpect.EOF)
        assert t.exitstatus == 0
        with ZipFile(target) as z:
            styles = ET.fromstring(z.read("xl/styles.xml"))
            fonts = styles.find("{*}fonts")
            formats = styles.find("{*}cellXfs")
            sheet = ET.fromstring(z.read("xl/worksheets/sheet1.xml"))
            bold = []
            for c in sheet.findall(".//{*}c"):
                fmt = formats[int(c.get("s","0"))]
                font = fonts[int(fmt.get("fontId","0"))]
                if font.find("{*}b") is not None:
                    bold.append(c.get("r"))
        numbers = [float(c.findtext("{*}v")) for c in sheet.findall(".//{*}c")
                   if c.get("r") in bold and c.get("t","n") == "n"]
        print(target, "bold", bold, "numeric sum", sum(numbers), flush=True)
