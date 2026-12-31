"""Check what our private terminal sends. No desktop clipboard is used."""
import base64
from pathlib import Path
import re
import shutil
import pexpect

right, down, extend = b"\x1b[C", b"\x1b[B", b"\x1b[1;2B"

def run(name, options):
    file = name + ".xlsx"
    if Path(file).exists():
        raise SystemExit("Use an empty folder with ledger.xlsx")
    shutil.copyfile("ledger.xlsx", file)
    p = pexpect.spawn("dnacalc", ["tui", file] + options, dimensions=(24, 110), timeout=10)

    def step(keys):
        if keys:
            p.send(keys)
        output = b""
        try:
            while True:
                output += p.read_nonblocking(65536, timeout=0.3)
        except (pexpect.TIMEOUT, pexpect.EOF):
            return output

    try:
        p.expect(b"keys")
        start = p.before + p.after + step(b"")
        print(name, "grid", re.findall(rb".{0,32}400\.00", start))
        step(right + down + extend)
        sent = step(b"\x03")
        data = base64.b64decode(re.search(rb"\x1b\]52;c;([a-zA-Z0-9+/=]+)",sent)[1])
        print("Clipboard", data)
        step(right + b"\x16")
        step(b"\x1b")
        step(b"\x1b[1;5H" + right * 3 + down)
        step(b"\x1b[200~" + data + b"\x1b[201~")
        step(b"\x13")
        step(b"\x11")
        print("Exited", not p.isalive())
    finally:
        p.close(force=True)

run("default", [])
run("workbook", ["--colors", "workbook"])
