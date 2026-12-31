"""Use only clipboard text emitted by dnacalc in a private terminal."""
import base64
import pexpect
import shutil
import subprocess
import time

down, across, home = "\x1b[B", "\x1b[1;2C", "\x1b[1;5H"
for tag, row, internal in [
    ("refusal", 2, False), ("blank", 3, False),
    ("error", 4, False), ("price", 5, False),
    ("stopped", 2, True), ("allowed", 5, True)
]:
    path = tag + ".xlsx"
    shutil.copyfile("prices.xlsx", path)
    with pexpect.spawn("dnacalc", ["tui", path], dimensions=(25, 126), encoding="utf8", timeout=10) as p:
        p.expect("F1 keys")
        p.send(down * (row - 1) + across * 3)
        p.send("\x03")
        p.expect(r"\x1b\]52;c;([A-Za-z0-9+/=]+)")
        data = base64.b64decode(p.match[1]).decode()
        print(tag, repr(data))
        if not internal:
            p.send("\x1b")
            time.sleep(.35)
        p.send(home + down * 6)
        if internal:
            p.send("/Paste Values\r")
            p.send("\x1b")
            time.sleep(.35)
        else:
            p.send("\x1b[200~" + data + "\x1b[201~")
        p.send("\x13")
        p.expect("Saved")
        p.send("\x11")
        p.expect(pexpect.EOF)
    assert p.exitstatus == 0
    saved = subprocess.check_output(["dnacalc","text",path],text=True)
    print([line for line in saved.splitlines() if "7 " in line])
