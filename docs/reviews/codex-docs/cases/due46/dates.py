import base64
import json
import pexpect
import shutil
import subprocess
import time

def term(file):
    return pexpect.spawn("dnacalc", ["tui", file, "--locale", loc],
                         dimensions=(26,126), encoding="utf8", timeout=15)

def finish(p):
    p.send("\x13")
    p.expect_exact("Saved")
    p.send("\x11")
    p.expect(pexpect.EOF)

down, right, extend = "\x1b[B", "\x1b[C", "\x1b[1;2B"
for loc in ["ja-JP", "ko-KR", "en-US"]:
    for tag in ["short", "internal", "iso"]:
        name = loc+"-"+tag
        path = name+".xlsx"
        shutil.copyfile("invoices.xlsx", path)
        with term(path) as src:
            src.expect_exact("F1 keys")
            src.send(down+extend*2)
            if tag != "iso":
                for key in ["/", "Apply Date Format", "\r"]:
                    src.send(key)
            src.send("\x03")
            src.expect(r"\x1b\]52;c;([A-Za-z0-9+/=]+)")
            dates = base64.b64decode(src.match[1]).decode()
            if tag == "internal":
                src.send(right)
                src.send("\x16")
            src.send("\x1b")
            time.sleep(.25)
            finish(src)
        assert src.exitstatus == 0
        if tag != "internal":
            with term(path) as dst:
                dst.expect_exact("F1 keys")
                dst.send("\x1b[1;5H"+right+down)
                dst.send("\x1b[200~"+dates+"\x1b[201~")
                finish(dst)
            assert dst.exitstatus == 0
        def cli(command,*args):
            return json.loads(subprocess.check_output(
                ["dnacalc",command,path,*args,"--locale",loc,"--json"]))
        cells = cli("get","A2","B2","A3","B3","A4","B4","D5","E5")["cells"]
        print(name, repr(dates), [c.get("value",{}).get("value") for c in cells],flush=True)
        assert cli("diff")["matched"] == 8
        cli("print","--out",name+".pdf")
