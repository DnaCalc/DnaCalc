"""After format.py. Send only the payment text between private terminals."""
import base64
import json
import pexpect
import shutil
import subprocess
from dnacalc import Engine

with Engine() as engine:
    b = engine.new_workbook()
    b["A1:B4"] = [["Due", 2289.67], ["Paid", None], ["Balance", None], ["Receipts", None]]
    b["B3"] = "=B1-SUM(B2)"
    b["B4"] = "=COUNT(B2)"
    b.application.get("Range", "A1:B4").ColumnWidth = 20
    b.calculate(True)
    b.save("receipt.xlsx")

def terminal(file):
    return pexpect.spawn("dnacalc", ["tui", file, "--locale", locale],
                         dimensions=(26,126), timeout=15, encoding="utf8")

for locale in ["en-ZA", "en-GB", "en-US"]:
    for tag in ["apply", "save"]:
        name = locale + "-" + tag
        with terminal(name+".xlsx") as src:
            src.expect_exact("F1 keys")
            src.send("\x1b[C"+"\x1b[B"*3)
            src.send("\x03")
            src.expect(r"\x1b\]52;c;([A-Za-z0-9+/=]+)")
            payment = base64.b64decode(src.match[1]).decode()
            src.send("\x11")
            src.expect(pexpect.EOF)
        assert src.exitstatus == 0
        path = "paid-"+name+".xlsx"
        shutil.copyfile("receipt.xlsx", path)
        with terminal(path) as dst:
            dst.expect_exact("F1 keys")
            dst.send("\x1b[C\x1b[B")
            dst.send("\x1b[200~"+payment+"\x1b[201~")
            dst.send("\x13")
            dst.expect_exact("Saved")
            dst.send("\x11")
            dst.expect(pexpect.EOF)
        assert dst.exitstatus == 0
        def cli(command, *args):
            return json.loads(subprocess.check_output(
                ["dnacalc",command,path,*args,"--locale",locale,"--json"]))
        print(path, repr(payment), [c["value"]["value"] for c in cli("get","B2","B3","B4")["cells"]], flush=True)
        assert cli("diff")["matched"] == 2
        cli("print", "--out", path+".pdf")
