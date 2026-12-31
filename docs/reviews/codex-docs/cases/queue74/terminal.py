import shutil
import pexpect

def edit(file, history):
    shutil.copyfile("queue.xlsx", file)
    with pexpect.spawn("dnacalc", ["tui", file, "--locale", "en-US"],
                       dimensions=(26, 126), encoding="utf8", timeout=15) as user:
        user.delaybeforesend = 0.12
        user.expect("keys")
        for command in ["\x1b[B", "/", "Delete Sheet Rows", "\r", "\x1b", *history]:
            user.send(command)
        user.send("\x13")
        user.expect("Saved")
        user.send("\x11")
        user.expect(pexpect.EOF)

edit("removed.xlsx", [])
edit("undo.xlsx", ["\x1a"])
edit("redo.xlsx", ["\x1a", "\x19"])
