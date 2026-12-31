"""Use with invoice.xlsx and pexpect in an empty folder. No system clipboard."""
from contextlib import contextmanager
import json
import pexpect
import shutil
import subprocess
import time

right, down, enter = "\x1b[C", "\x1b[B", "\r"
save, quit = "\x13", "\x11"

@contextmanager
def opened(path):
    p = pexpect.spawn("dnacalc", ["tui", path], dimensions=(26,126), encoding="utf8", timeout=10)
    try:
        p.expect_exact("F1 keys")
        yield p
        p.send(quit)
        p.expect(pexpect.EOF)
    finally:
        p.close(force=True)
    assert p.exitstatus == 0

def put(p, row, amount):
    p.send(right * 2 + down * (row - 1))
    p.send(str(amount) + enter)
    time.sleep(.25)

def write(p):
    p.send(save)
    p.expect_exact("Saved")

def cli(*args):
    return json.loads(subprocess.check_output(["dnacalc", *args, "--json"]))

def check(path):
    cells = cli("get", path, "C2", "C3", "C4", "D4")["cells"]
    result = [cell.get("value",{}).get("value") for cell in cells]
    print(path, result, cli("diff", path)["matched"], "matches")
    return result

for mode in ("idle","edit","quit","reopen","script"):
    path = mode + ".xlsx"
    shutil.copyfile("invoice.xlsx",path)
    with opened(path) as first:
        if mode == "script":
            cli("set", path, "C2", "150", "--out", path)
        else:
            with opened(path) as second:
                put(second, 2, 150)
                write(second)
        time.sleep(1.1)
        assert check(path) == [150, None, 150, 450]
        shutil.copyfile(path, mode+"-paid.xlsx")
        if mode == "edit":
            put(first, 3, 450)
        if mode not in ("quit","reopen"):
            write(first)
    if mode == "reopen":
        with opened(path) as fresh:
            put(fresh, 3, 450)
            write(fresh)
    check(path)
    cli("print", path, "--out", mode + ".pdf")
