"""Repeat the review in the Linux terminal. Run beside the three starting files."""
import pexpect
import shutil
from zipfile import ZipFile
from xml.etree import ElementTree as ET

for mode in ("spill", "separate", "index"):
    for route, cell, choice in [
        ("before", "B2", "Select All Dependents"),
        ("after", "B2", "Select All Dependents"),
        ("back", "F7", "Select All Precedents"),
        ("whole", "E2:E4", "Select All Dependents"),
    ]:
        target = f"{mode}-{route}.xlsx"
        shutil.copyfile(mode + ".xlsx", target)
        with pexpect.spawn("dnacalc", ["tui", target, "--locale", "en-US"],
                           dimensions=(26,126), timeout=15, encoding="utf8") as t:
            t.delaybeforesend = .06
            t.expect_exact("F1 keys")
            edit = [] if route == "before" else ["\x07", "B2", "\r", "250", "\r"]
            for key in edit + ["\x07", cell, "\r", "/", choice, "\r", "\x02", "\x13"]:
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
