"""Run with orders.xlsx and the released dnacalc on PATH."""
import json
import pexpect
import shutil
import subprocess

extend_down, extend_right, down = "\x1b[1;2B", "\x1b[1;2C", "\x1b[B"
selection = [extend_down] * 2 + [extend_right] * 3
for name, keys in [("visible", selection + ["\x1b;"]), ("range", selection), ("one", [])]:
    path = name + ".xlsx"
    shutil.copyfile("orders.xlsx", path)
    with pexpect.spawn("dnacalc", ["tui", path], dimensions=(26,126), timeout=10, encoding="utf8") as p:
        p.expect("F1 keys")
        for key in keys + ["/", "Sort Ascending", "\r", down, "\r", "\x13"]:
            p.send(key)
        p.expect("Saved")
        p.send("\x11")
        p.expect(pexpect.EOF)
    assert p.exitstatus == 0
    cells = json.loads(subprocess.check_output(["dnacalc","get",path,"A1","A2","A3","A4",
                                               "A5","A6","G1","G2","G3","--json"]))["cells"]
    print(name, [cell["value"]["value"] for cell in cells])
    subprocess.run(["dnacalc","diff",path], check=True)
    subprocess.run(["dnacalc","print",path,"--out",name+".pdf"], check=True)
