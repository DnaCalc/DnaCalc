from pathlib import Path
import json
import shutil
import subprocess
import pexpect

for src, name, keys in [
    ("extra","six","6\r"), ("extra","confirm","6\r\t120\r"),
    ("extra","correct","6\r\t125\r"), ("extra","undo","6\r\t120\r\x1a"),
    ("start","protected","6\r\t35\r"), ("source","original","6\r\t125\r")
]:
    path = name+".xlsx"
    shutil.copyfile(src+".xlsx",path)
    with pexpect.spawn("dnacalc",["tui",path,"--app"],dimensions=(24,110),timeout=12) as p:
        p.expect(b"Tab next")
        p.send(keys.encode())
        p.send(b"\x13")
        p.expect(b"Saved")
        Path(name+".raw").write_bytes(p.before)
        p.send(b"\x11")
        p.expect(pexpect.EOF)
    cells = json.loads(subprocess.check_output(
        ["dnacalc","get",path,"A5","B2","B5","C2","D2","--json"]))["cells"]
    print(name,[c.get("value",{}).get("value") for c in cells])
    print(json.loads(subprocess.check_output(["dnacalc","diff",path,"--json"]))["matched"])
    subprocess.run(["dnacalc","print",path,"--out",name+".pdf"],check=True,stdout=subprocess.DEVNULL)
