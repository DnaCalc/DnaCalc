"""Requires dnacalc on PATH and Python pexpect. Run next to loads.xlsx."""
import shutil
import pexpect
for name, after in [("move", ""), ("undo", "\x1a"), ("redo", "\x1a\x19")]:
    file = name + ".xlsx"
    shutil.copyfile("loads.xlsx", file)
    with pexpect.spawn("dnacalc", ["tui", file, "--locale", "en-US"],
                       dimensions=(22, 126), encoding="utf8", timeout=15) as term:
        term.expect_exact("F1 keys")
        for key in ["\x07", "A3:C3", "\r", "\x18", "\x07", "A7", "\r", "\x16", *after, "\x13"]:
            term.send(key)
        term.expect_exact("Saved")
        term.send("\x11")
        term.expect(pexpect.EOF)
    assert term.exitstatus == 0
