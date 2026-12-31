"""Undo during a second offer after saving a complete group of inputs."""
import pexpect
import json
import shutil
import subprocess
import time

def cli(*args):
    return json.loads(subprocess.check_output(["dnacalc",*args,"--json"]))

undo, enter, tab, back = "\x1a", "\r", "\t", "\x7f"
apply = ["\x1b[F", "\x1b[Z", enter]
for mode, edit in [("during",[undo]),("omit",[]),("correct",[back]),("redo",[undo,"\x19"])]:
    name = "batch-" + mode
    path = name + ".xlsx"
    shutil.copyfile("batch.xlsx", path)
    with pexpect.spawn("dnacalc", ["tui",path,"--app"], dimensions=(30,120),
                       timeout=15, encoding="utf8") as term:
        term.expect_exact("Tab next")
        def commit(keys):
            for key in keys + [enter] + apply:
                term.send(key)
                time.sleep(.12)
            term.send("\x13")
            term.expect_exact("Saved")
            rows = cli("get",path,"B1","B2","B3","B4")["cells"]
            assert rows[-1]["cached"] == rows[-1]["value"]
            return [r["value"]["value"] for r in rows]
        original = commit([tab,"240000",tab,"0.08",tab,"16"])
        assert original[:3] == [240000,.08,16]
        result = commit(["\x1b[H",tab,tab,"0.09","5"] + edit)
        term.send("\x11")
        term.expect(pexpect.EOF)
    assert term.exitstatus == 0
    print(name,result,cli("diff",path)["matched"],flush=True)
    cli("print",path,"--out",name+".pdf")
