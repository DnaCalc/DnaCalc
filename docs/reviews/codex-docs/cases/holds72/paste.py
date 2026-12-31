"""Repeat the two pastes in fresh terminal sessions beside pay.xlsx."""
import pexpect
import shutil

for layout in ("across", "down"):
    file = layout + ".xlsx"
    shutil.copyfile("pay.xlsx", file)
    with pexpect.spawn("dnacalc", ["tui", file, "--locale", "en-US"],
                       dimensions=(26, 126), encoding="utf8", timeout=20) as term:
        term.expect_exact("F1 keys")
        for key in ["\x1b[1;2C"*3, "\x1b[1;2B"*3, "\x03", "\x1b[1;5H", "\x1b[B"*6]:
            term.send(key)
        for key in (["/", "Paste Transpose", "\r"] if layout == "across" else ["\x16"]):
            term.send(key)
        term.send("\x1b")
        term.send("\x13")
        term.expect_exact("Saved")
        term.send("\x11")
        term.expect(pexpect.EOF)
    assert term.exitstatus == 0
