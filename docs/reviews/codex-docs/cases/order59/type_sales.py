import shutil
import pexpect

for name in ["amount", "units"]:
    for tag, entries in [("5", ["5"]), ("5_2", ["5", "2"]), ("5_-2", ["5", "-2"]),
                         ("reapply", ["5"]), ("undo", ["5", "2"]), ("redo", ["5", "2"])]:
        file = f"grid-{name}-{tag}.xlsx"
        shutil.copyfile(name + ".xlsx", file)
        with pexpect.spawn("dnacalc", ["tui", file, "--locale", "en-US"],
                           dimensions=(26, 126), encoding="utf8", timeout=15) as term:
            term.expect_exact("F1 keys")
            term.delaybeforesend = 0.08
            term.send("\x1b[B" * 3)
            for entry in entries:
                term.send(entry)
                term.send("\r")
            if tag == "reapply":
                for key in ["\x1b[A", "/", "Reapply Filter", "\r"]:
                    term.send(key)
            if tag in ("undo", "redo"):
                term.send("\x1a")
            if tag == "redo":
                term.send("\x19")
            term.send("\x13")
            term.expect_exact("Saved")
            term.send("\x11")
            term.expect(pexpect.EOF)
        assert term.exitstatus == 0
        print(file)
