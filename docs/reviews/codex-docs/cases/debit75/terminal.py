import shutil
import pexpect

def edit(source, tag, command, history):
    file = source + "-" + tag + ".xlsx"
    shutil.copyfile(source + ".xlsx", file)
    moves = ["\x1b[B"] if command == "Hide Rows" else ["\x1b[B"]*2 + ["\x1b[C"]*2
    with pexpect.spawn("dnacalc", ["tui", file, "--locale", "en-US"],
                       dimensions=(26, 126), encoding="utf8", timeout=10) as user:
        user.delaybeforesend = 0.12
        user.expect("keys")
        for key in [*moves, "/", command, "\r", "\x1b", *history]:
            user.send(key)
        user.send("\x13")
        user.expect("Saved")
        user.send("\x11")
        user.expect(pexpect.EOF)

for mode in ("direct", "local"):
    edit(mode, "terminal", "Hide Rows", [])
    edit(mode, "filter", "Filter by Selected Cell's Value", [])
edit("direct", "undo", "Hide Rows", ["\x1a"])
edit("direct", "redo", "Hide Rows", ["\x1a","\x19"])
