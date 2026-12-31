"""Run in the folder with review.xlsx and the released CLI on PATH."""
from pathlib import Path
import pexpect
import shutil
import time

for trial, keys in [("enter", ["\r"]), ("escape", ["\x1b"]), ("undo", ["\r", "\x1a"])]:
    path = trial + ".xlsx"
    shutil.copyfile("review.xlsx", path)
    with pexpect.spawn("dnacalc", ["tui", path], dimensions=(26, 126),
                       encoding="utf8", timeout=12) as terminal:
        terminal.expect_exact("F1 keys")
        for key in ["\x1b[C", "\x1b[B", "\x1bOQ"]:
            terminal.send(key)
            time.sleep(0.2)
        terminal.expect_exact("Edit")
        print(trial, "@A2:A5" in terminal.before)
        for key in keys:
            terminal.send(key)
            time.sleep(0.35)
        terminal.send("\x13")
        terminal.expect_exact("Saved")
        terminal.send("\x11")
        terminal.expect(pexpect.EOF)
    assert terminal.exitstatus == 0
