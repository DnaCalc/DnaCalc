"""Run with contract.xlsx in a fresh directory."""
import json
from pathlib import Path
from shutil import copyfile
from subprocess import check_output
import pexpect

down, f2, enter = b"\x1b[B", b"\x1bOQ", b"\r"
escape, save, quit_key = b"\x1b", b"\x13", b"\x11"

def read(name):
    file = name + ".xlsx"
    cmd = ["dnacalc", "get", file, "A2", "A6", "B2", "C2", "--json"]
    cells = json.loads(check_output(cmd))["cells"]
    diff = json.loads(check_output(["dnacalc", "diff", file, "--json"]))
    print(name, [cell["value"]["value"] for cell in cells], "matched", diff["matched"])

def test(name, keys):
    file = name + ".xlsx"
    if Path(file).exists():
        raise FileExistsError(file)
    copyfile("contract.xlsx", file)
    with pexpect.spawn("dnacalc", ["tui", file, "--locale", "en-US"],
                       dimensions=(26, 126), timeout=10) as p:
        p.expect(b"keys")
        for key in [down, *keys, save, quit_key]:
            p.send(key)
            try:
                while p.read_nonblocking(65536, timeout=0.2):
                    pass
            except (pexpect.TIMEOUT, pexpect.EOF):
                pass
        p.expect(pexpect.EOF)
        p.close()
        assert p.exitstatus == 0
    read(name)

read("contract")
test("confirmed", [f2, enter])
test("cancelled", [f2, escape])
test("typed", [b"40:00", enter])
for name, text in [("asdate", "1/1/1900 4:00:00 PM"), ("ashours", "40:00")]:
    check_output(["dnacalc", "set", "contract.xlsx", "A2", text, "--out", name + ".xlsx"])
    read(name)
