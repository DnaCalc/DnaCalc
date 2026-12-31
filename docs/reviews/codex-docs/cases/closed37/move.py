"""Run in an empty directory with blank.xlsx, pexpect and the released CLI on PATH."""
import base64
import json
import pexpect
import shutil
import subprocess

def cli(*args):
    return json.loads(subprocess.check_output(["dnacalc",*args,"--json"]))

def terminal(name):
    return pexpect.spawn("dnacalc",["tui",name,"--locale","en-US"],
                         encoding="utf8",dimensions=(24,110),timeout=12)

def copy_text(t):
    t.send("\x1b[B\x1b[1;2B")
    t.send("\x03")
    t.expect(r"\x1b\]52;c;([A-Za-z0-9+/=]+)")
    return base64.b64decode(t.match[1]).decode()

def finish(t,save):
    if save:
        t.send("\x13")
        t.expect_exact("Saved")
    t.send("\x11")
    t.expect(pexpect.EOF)

for kind,first,last in [("words","31 Jan 2029","31 Jan 2030"),
                        ("iso","2029-01-31","2030-01-31")]:
    source = kind+".xlsx"
    cli("set","blank.xlsx","A2",first,"A3",last,"--out",source)
    with terminal(source) as t:
        t.expect_exact("F1 keys")
        text = copy_text(t)
        finish(t,False)
    assert t.exitstatus == 0
    print(kind,repr(text))
    for mode in ("terminal","internal","typed"):
        name = kind+"-"+mode+".xlsx"
        shutil.copyfile(source,name)
        with terminal(name) as t:
            t.expect_exact("F1 keys")
            if mode == "internal":
                assert copy_text(t) == text
                t.send("\x1b[C")
                t.send("\x16")
                t.send("\x1b")
            else:
                t.send("\x1b[C\x1b[B")
                if mode == "terminal":
                    t.send("\x1b[200~"+text+"\x1b[201~")
                else:
                    t.send(first+"\r")
                    t.send(last+"\r")
            finish(t,True)
        assert t.exitstatus == 0
        values = cli("get",name,"A2","B2","A3","B3","D3","E4","F3")["cells"]
        print(name,[v.get("value",{}).get("value") for v in values],cli("diff",name)["matched"],flush=True)
        cli("print",name,"--out",name+".pdf")
