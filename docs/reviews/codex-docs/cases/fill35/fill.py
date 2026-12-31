"""Run beside budget.xlsx and months.xlsx with pexpect and the Linux CLI."""
import json
import shutil
import subprocess
from xml.etree import ElementTree as ET
from zipfile import ZipFile

import pexpect

right, down = "\x1b[C", "\x1b[B"
shift_right, shift_down, visible = "\x1b[1;2C", "\x1b[1;2B", "\x1b;"
undo, save, quit_key = "\x1a", "\x13", "\x11"

def cli(*args):
    return json.loads(subprocess.check_output(["dnacalc", *args, "--json"]))

def check(source, start, move, extend, fill, addresses):
    for action, keys in [
        ("single", [move, visible, fill]),
        ("span", [extend, fill]),
        ("split", [extend, visible, fill]),
        ("undo", [extend, fill, undo]),
        ("copy", ["\x03", move, "\x16"]),
        ("plain", [move, fill])
    ]:
        file = source + "-" + action + ".xlsx"
        shutil.copyfile(source + ".xlsx", file)
        with pexpect.spawn("dnacalc", ["tui", file, "--locale", "en-US"],
                           dimensions=(26,126), encoding="utf8", timeout=30) as term:
            term.expect_exact("F1 keys")
            for key in start + keys + [save]:
                term.send(key)
            term.expect_exact(["Saved", file])
            screen = term.before
            term.send(quit_key)
            term.expect(pexpect.EOF)
        assert term.exitstatus == 0
        assert "Review paste" not in screen
        with ZipFile(file) as z:
            sheet = ET.fromstring(z.read("xl/worksheets/sheet1.xml"))
            hidden = './/{*}row[@r="3"]' if source == "budget" else './/{*}col[@min="2"]'
            assert sheet.find(hidden).get("hidden") == "1"
            values = {c.get("r"):c.findtext("{*}v") for c in sheet.findall(".//{*}c")}
        answer = cli("get", file, *addresses)["cells"]
        read = [c["value"]["value"] for c in answer]
        assert read == [float(values[a]) for a in addresses]
        matched = cli("diff", file)["matched"]
        cli("print", file, "--out", file + ".pdf")
        print(file, read, matched, flush=True)

check("budget", [right, down], down, shift_down, "\x04", ["B2","B3","B4","B5"])
check("months", [down], right, shift_right, "\x12", ["A2","B2","C2","D2"])
