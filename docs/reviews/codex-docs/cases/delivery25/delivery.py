"""Replay the terminal's own clipboard bytes, without reading a system clipboard."""
import base64
from pathlib import Path
import re
import shutil
import subprocess
import time
import pexpect

right, down = b"\x1b[C", b"\x1b[B"
save, quit_key = b"\x13", b"\x11"

def terminal(name, app, keys):
    path = name + ".xlsx"
    shutil.copyfile("delivery.xlsx", path)
    p = pexpect.spawn("dnacalc", ["tui", path] + (["--app"] if app else []),
                      dimensions=(28, 120), timeout=10)
    p.delaybeforesend = 0.04
    output = b""
    try:
        p.expect(b"F1 keys")
        for key in keys:
            p.send(key)
            until = time.monotonic() + 1
            try:
                while time.monotonic() < until:
                    output += p.read_nonblocking(65536, timeout=0.15)
            except pexpect.TIMEOUT:
                pass
        if save in keys:
            assert b"Saved" in output
        p.send(quit_key)
        p.expect(pexpect.EOF)
    finally:
        p.close(force=True)
    assert p.exitstatus == 0
    if save in keys:
        print(name, flush=True)
        subprocess.run(["dnacalc","text",path], check=True)
        subprocess.run(["dnacalc","diff",path], check=True)
    return output

def paste(data):
    return b"\x1b[200~" + data + b"\x1b[201~"

source = terminal("source", False, [right, b"\x03", b"\x1b"])
data = base64.b64decode(re.search(rb"\x1b\]52;c;([a-zA-Z0-9+/=]+)", source)[1])
print("Clipboard", repr(data))
terminal("app", True, [b"\t", paste(data), b"\r", save])
terminal("grid", False, [right, down, paste(data), save])
terminal("plain", True, [b"\t", paste(data.strip(b'"')), b"\r", save])
terminal("line", True, [b"\t", paste(b"Monday Collect"), b"\r", save])
