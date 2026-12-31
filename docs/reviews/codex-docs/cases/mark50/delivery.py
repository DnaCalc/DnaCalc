"""Edit delivery in a private 126 by 26 terminal and check the three charges."""
import io
import json
from pathlib import Path
import shutil
import subprocess
import pexpect

def inspect(name):
    book = name + ".xlsx"
    def run(cmd, *args):
        proc = subprocess.run(["dnacalc", cmd, book, *args, "--json"],
                              check=False, capture_output=True)
        assert proc.returncode in ([0, 1] if cmd == "diff" else [0])
        Path(name + "." + cmd).write_bytes(proc.stdout)
        return json.loads(proc.stdout)
    data = run("get", "C2", "C3", "C4")["cells"]
    result = run("diff")
    assert run("print", "--out", name + ".pdf")["pages"] == 1
    print(name, [(c["cached"]["value"], c["value"]["value"]) for c in data],
          result["matched"], flush=True)

def terminal(name, edit, f9):
    book = name + ".xlsx"
    with pexpect.spawn("dnacalc", ["tui",book], dimensions=(26,126),
                       encoding="utf8", timeout=30) as p:
        log = io.StringIO()
        p.logfile_read = log
        p.expect_exact("F1 keys")
        if edit:
            p.send("\x1b[C\x1b[B")
            p.send("90")
            p.send("\r")
            p.expect_exact("Ready")
        if f9:
            p.send("\x1b[20~")
        p.send("\x13")
        p.expect_exact("Saved")
        p.send("\x11")
        p.expect(pexpect.EOF)
    assert p.exitstatus == 0
    Path(name + ".raw").write_text(log.getvalue())
    inspect(name)

for name in ("marked", "visible", "direct", "flag"):
    inspect(name)
    shutil.copyfile(name + ".xlsx", name + "-term.xlsx")
    terminal(name + "-term", True, True)
for name, edit in (("unchanged", False), ("enter", True)):
    shutil.copyfile("marked.xlsx", name + ".xlsx")
    terminal(name, edit, False)
subprocess.run(["dnacalc","set","marked.xlsx","B2","90","--out","set.xlsx"],check=True)
inspect("set")
