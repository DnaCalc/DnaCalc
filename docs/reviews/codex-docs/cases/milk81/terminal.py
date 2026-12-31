"""Run beside orders.xlsx and lookup.xlsx with pexpect installed."""
import shutil
import pexpect

for source in ["orders", "lookup"]:
    for mode, keys in [("confirm", ["\r"]), ("escape", ["\x1b"]), ("undo", ["\r", "\x1a"])]:
        copy = source + "-" + mode + ".xlsx"
        shutil.copyfile(source + ".xlsx", copy)
        with pexpect.spawn("dnacalc", ["tui", copy, "--locale", "en-US"],
                           dimensions=(26, 126), encoding="utf8", timeout=15) as term:
            term.expect_exact("F1 keys")
            for key in ["\x07", "C3", "\r", "\x1bOQ"]:
                term.send(key)
            term.expect_exact("Edit")
            print(copy, term.before[-180:])
            for key in [*keys, "\x07", "A5", "\r", "Milk", "\t", "4", "\r", "\x13"]:
                term.send(key)
            term.expect_exact("Saved")
            term.send("\x11")
            term.expect(pexpect.EOF)
        assert term.exitstatus == 0
