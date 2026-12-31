"""Start with the original planner.xlsx. Test an already-open App without any typed input."""
import pexpect
import shutil
import subprocess
import json

def cli(*args):
    return json.loads(subprocess.check_output(["dnacalc", *args, "--json"]))

def read(path):
    cells = cli("get",path,"B1","B2","B4")["cells"]
    print(path, [c["value"]["value"] for c in cells], cells[-1]["cached"]["value"],
          cli("diff",path)["matched"])

for mode in ("save","quit"):
    path = mode+".xlsx"
    shutil.copyfile("planner.xlsx", path)
    t = pexpect.spawn("dnacalc", ["tui", path, "--app"], dimensions=(24,110), encoding="utf8", timeout=10)
    try:
        t.expect_exact("F1 keys")
        cli("set",path,"B1","300000","B2","0.08","--out",path)
        read(path)
        if mode=="save":
            t.send("\x13")
            t.expect_exact("Saved")
        t.send("\x11")
        t.expect(pexpect.EOF)
    finally:
        t.close(force=True)
    assert t.exitstatus == 0
    read(path)
