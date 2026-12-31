"""Run in a fresh folder after timesheet.py."""
from pathlib import Path
from shutil import copyfile
from subprocess import check_output
import json
import pexpect

right, down, f2, enter = b"\x1b[C", b"\x1b[B", b"\x1bOQ", b"\r"
escape, undo, save, quit_key = b"\x1b", b"\x1a", b"\x13", b"\x11"

def confirm(source, name, keys):
    file = name + ".xlsx"
    if Path(file).exists():
        raise FileExistsError(file)
    copyfile(source + ".xlsx", file)
    with pexpect.spawn("dnacalc", ["tui", file, "--locale", "en-US"],
                       dimensions=(26, 126), timeout=10) as p:
        p.expect(b"keys")
        for key in [right, down, f2, *keys, save, quit_key]:
            p.send(key)
            try:
                while p.read_nonblocking(65536, timeout=0.2):
                    pass
            except (pexpect.TIMEOUT, pexpect.EOF):
                pass
        p.expect(pexpect.EOF)
        p.close()
        assert p.exitstatus == 0
    print(check_output(["dnacalc", "text", file], text=True))
    result = check_output(["dnacalc", "diff", file, "--json"])
    print(name, "matched", json.loads(result)["matched"])

confirm("timesheet", "confirmed", [enter])
confirm("timesheet", "cancelled", [escape])
confirm("timesheet", "undone", [enter, undo])
confirm("earlier", "rounded", [enter])
confirm("whole", "exact", [enter])
