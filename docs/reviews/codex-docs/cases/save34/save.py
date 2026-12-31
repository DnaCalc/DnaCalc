"""Save the same change immediately or after calculation in a Linux terminal."""
from pathlib import Path
import json
import shutil
import subprocess
import time
import pexpect


def trial(view, timing):
    book = view + "-" + timing + ".xlsx"
    shutil.copyfile("schedule.xlsx", book)
    args = ["tui", book] + (["--app"] if view == "app" else [])
    with pexpect.spawn("dnacalc", args, dimensions=(25, 110), encoding="utf8", timeout=10) as term:
        term.delaybeforesend = 0
        term.expect_exact("0.096455723" if view == "app" else "F1 keys")
        time.sleep(0.2)
        term.send("\t" if view == "app" else "\x1b[C\x1b[B")
        time.sleep(0.08)
        term.send("2028-01-31")
        time.sleep(0.07)
        if timing == "early":
            term.send("\r\x13")
        else:
            term.send("\r")
            time.sleep(0.5)
            term.send("\x13")
        term.expect_exact("Saved")
        if view == "app":
            print(book, "last due date shown before Saved", "2047-12-31" in term.before)
        time.sleep(0.3)
        term.send("\x11")
        term.expect(pexpect.EOF)
    assert term.exitstatus == 0
    result = subprocess.run(["dnacalc", "diff", book, "--json"], capture_output=True, text=True)
    report = json.loads(result.stdout)
    print(book, "exit", result.returncode, "missing", report["missing"], "matched", report["matched"])
    for line in subprocess.check_output(["dnacalc", "text", book], text=True).splitlines():
        if line.split()[0] in ["Sheet1!B2", "Sheet1!B3", "Sheet1!B242", "Sheet1!J6", "Sheet1!J7"]:
            print(line)


if __name__ == "__main__":
    for view in ["app", "grid"]:
        for timing in ["early", "late"]:
            trial(view, timing)
