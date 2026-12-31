import base64
import json
import pexpect
import shutil
import subprocess
import time

down, right, extend = "\x1b[B", "\x1b[C", "\x1b[1;2C"
for tag in ["transfer", "internal", "colon", "undo", "redo", "english", "ampm"]:
    locale = "en-US" if tag == "english" else "fi-FI"
    name = tag + ".xlsx"
    shutil.copyfile("night.xlsx", name)
    with pexpect.spawn("dnacalc", ["tui", name, "--locale", locale],
                       encoding="utf8", dimensions=(24,120), timeout=20) as p:
        p.expect_exact("F1 keys")
        p.send(right+down+extend)
        if tag == "ampm":
            for key in ["/","Apply Time Format","\r"]:
                p.send(key)
        p.send("\x03")
        p.expect(r"\x1b\]52;c;([A-Za-z0-9+/=]+)[\x07\x1b]")
        clip = base64.b64decode(p.match[1]).decode()
        if tag == "internal":
            p.send(down)
            p.send("\x16")
        else:
            p.send("\x1b")
            time.sleep(.25)
            p.send(down)
            if tag == "colon":
                clip = clip.replace(".", ":")
            p.send("\x1b[200~"+clip+"\x1b[201~")
            if tag in ["undo", "redo"]:
                p.send("\x1a")
            if tag == "redo":
                p.send("\x19")
        p.send("\x13")
        p.expect_exact("Saved")
        p.send("\x11")
        p.expect(pexpect.EOF)
    assert p.exitstatus == 0
    def cli(command,*args):
        return json.loads(subprocess.check_output(
            ["dnacalc",command,name,*args,"--locale",locale,"--json"]))
    cells = cli("get","B2","C2","F2","B3","C3","D3","E3","F3")["cells"]
    print(tag,repr(clip),[c.get("value",{}).get("value") for c in cells],flush=True)
    print(cli("diff")["matched"],flush=True)
    cli("print","--out",tag+".pdf")
