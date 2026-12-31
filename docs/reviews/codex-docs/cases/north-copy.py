"""Observe only the output of our own terminal process. No system clipboard access."""
import base64
import pathlib
import re
import shutil
import pexpect

if pathlib.Path("book.xlsx").exists():
    raise SystemExit("Run in an empty test folder with north.xlsx")
shutil.copyfile("north.xlsx", "book.xlsx")
proc = pexpect.spawn("dnacalc", ["tui", "book.xlsx"], dimensions=(24, 126), timeout=15)

def step(key):
    proc.send(key)
    data = b""
    try:
        while True:
            data += proc.read_nonblocking(65536, timeout=0.4)
    except (pexpect.TIMEOUT, pexpect.EOF):
        return data

def clipboard(stream):
    return [base64.b64decode(text).decode().splitlines()
            for text in re.findall(rb"\x1b\]52;c;([a-zA-Z0-9+/=]+)", stream)]

right, down, extend = b"\x1b[C", b"\x1b[B", b"\x1b[1;2B"
try:
    proc.expect(b"keys")
    first = step(right) + step(down) + step(extend) + step(b"\x03")
    second = step(b"\x1b") + step(b"\x1b[1;5H")
    second += step(right) + step(down) + step(extend)
    second += step(b"\x1b;") + step(b"\x03")
    second += step(right * 4) + step(down * 2) + step(b"\x16")
    second += step(b"\x1b") + step(b"\x13") + step(b"\x11")
    print("First copy sent", clipboard(first))
    print("Visible cells through exit sent", clipboard(second))
    print("Last terminal text", clipboard(first + second)[-1])
    print("Exited", not proc.isalive())
finally:
    proc.close(force=True)
