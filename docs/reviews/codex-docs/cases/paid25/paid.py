"""Run beside the blank Paid column in bills.xlsx with the Linux release on PATH."""
import json
import pexpect
import shutil
import subprocess
import time

commands = json.loads(subprocess.check_output(["dnacalc", "skin", "catalogue", "--json"]))["commands"]
for command in commands:
    if command["id"] in ["grid.insert-checkboxes", "grid.toggle-checkboxes"]:
        print(command["label"], command["enabled_when"], command["does"])

right, down, extend = "\x1b[C", "\x1b[B", "\x1b[1;2B"
home, escape = "\x1b[1;5H", "\x1b"
choose = right * 2 + down
for name in ["group", "single", "typed"]:
    path = name + ".xlsx"
    shutil.copyfile("bills.xlsx", path)
    p = pexpect.spawn("dnacalc", ["tui", path], dimensions=(26,126), encoding="utf-8", timeout=10)
    try:
        p.expect("F1 keys")
        p.send(choose + extend * 2)
        time.sleep(.25)
        p.send("/insert checkbox\r")
        p.expect_exact("[ ]")
        time.sleep(.25)
        if name == "single":
            p.send(home + choose)
        if name == "typed":
            p.send(home + choose)
            for _ in range(3):
                p.send("TRUE\r")
                time.sleep(.2)
        else:
            for word in ["Tick or Clear Checkbox", "tick", "checkbox"]:
                p.send("/")
                p.expect_exact("Commands:")
                p.send(word)
                result = p.expect_exact(["No command has these words.", "Insert Checkbox"])
                print(name, word, p.after)
                p.send(escape)
                time.sleep(.25)
        p.send("\x13")
        p.expect("Saved")
        p.send("\x11")
        p.expect(pexpect.EOF)
    finally:
        p.close(force=True)
    assert p.exitstatus == 0
    subprocess.run(["dnacalc","get",path,"C2","C3","C4","D5"], check=True)
    subprocess.run(["dnacalc","diff",path], check=True)
