"""With prices.xlsx, pexpect and the Linux CLI on PATH."""
import json
import pexpect
import shutil
import subprocess
import time

def cli(*args):
    return subprocess.check_output(["dnacalc", *args], text=True)

for item in json.loads(cli("skin", "catalogue", "--json"))["commands"]:
    if item["id"] == "classic.paste-special":
        print(item["does"])

right, down, left, extend = "\x1b[C", "\x1b[B", "\x1b[D", "\x1b[1;2B"
copy, special, escape, enter = "\x03", "\x1b\x16", "\x1b", "\r"
for mode in ("menu", "values", "undo", "link"):
    path = mode + ".xlsx"
    shutil.copyfile("prices.xlsx", path)
    p = pexpect.spawn("dnacalc", ["tui",path], dimensions=(34,126), encoding="utf8", timeout=8)
    def send(key):
        p.send(key)
        time.sleep(.16)
    try:
        p.expect_exact("F1 keys")
        send(right * 2 + down + extend * 4)
        send(copy)
        send(left)
        if mode == "link":
            send("/")
            send("Paste Link")
            send(enter)
        else:
            send(special)
            p.expect_exact("Transpose")
            if mode == "menu":
                for _ in range(8):
                    send(down)
                send(escape)
                for query in ("Skip Blanks", "Multiply", "Paste Add"):
                    send("/")
                    p.expect_exact("Commands:")
                    send(query)
                    p.expect_exact("No command has these words.")
                    print(query, p.after)
                    send(escape)
                send(escape)
            else:
                send(enter)
                if mode == "undo":
                    send("\x1a")
        if mode != "menu":
            send("\x13")
            p.expect_exact("Saved")
        send("\x11")
        p.expect(pexpect.EOF)
    finally:
        p.close(force=True)
    assert p.exitstatus == 0
    print(cli("get", path, "B3", "B4", "B7", "D7"))
    print(cli("diff", path))
    print(cli("print", path, "--out", mode + ".pdf"))
