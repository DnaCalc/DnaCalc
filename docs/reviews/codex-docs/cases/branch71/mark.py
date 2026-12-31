"""Mark every cell found in each terminal review. Start beside linked.xlsx and local.xlsx."""
from zipfile import ZipFile
from xml.etree import ElementTree as ET
import pexpect
import shutil

for layout in ("linked", "local"):
    for cell, choice in [("B2", "All Dependents"), ("D4", "All Precedents"),
                         ("B2", "Direct Dependents"), ("D4", "Direct Precedents")]:
        path = layout + "-" + choice.replace(" ", "") + ".xlsx"
        shutil.copyfile(layout + ".xlsx", path)
        with pexpect.spawn("dnacalc", ["tui", path, "--locale", "en-US"],
                           dimensions=(26, 126), encoding="utf8", timeout=15) as p:
            p.expect_exact("F1 keys")
            for key in ["\x1b[6;5~", "\x07", "B2", "\r", "250", "\r",
                        "\x07", cell, "\r", "/", "Select " + choice, "\r", "\x02", "\x13"]:
                p.send(key)
            p.expect_exact("Saved")
            p.send("\x11")
            p.expect(pexpect.EOF)
        assert p.exitstatus == 0
        with ZipFile(path) as z:
            styles = ET.fromstring(z.read("xl/styles.xml"))
            for sheet, file in [("Rates", "sheet1"), ("Orders", "dnaSheet1")]:
                grid = ET.fromstring(z.read("xl/worksheets/" + file + ".xml"))
                marked = []
                for c in grid.findall(".//{*}c"):
                    fmt = styles.find("{*}cellXfs")[int(c.get("s", "0"))]
                    font = styles.find("{*}fonts")[int(fmt.get("fontId", "0"))]
                    if font.find("{*}b") is not None:
                        marked.append(c.get("r"))
                print(path, sheet, marked, flush=True)
