"""Run with Python 3, pexpect and the released dnacalc on PATH."""
import shutil
import pexpect

for source in ("pay", "swap"):
    for mode in ("down", "row", "undo", "redo", "right", "back"):
        path = "term-" + source + "-" + mode + ".xlsx"
        shutil.copyfile(source + ".xlsx", path)
        with pexpect.spawn("dnacalc", ["tui", path, "--locale", "en-US"],
                           dimensions=(26, 126), encoding="utf8", timeout=15) as p:
            p.expect_exact("F1 keys")
            select = ["\x07", "A2:C2", "\r"]
            keys = select + ["/", "Insert Cells", "\r"]
            if mode == "row":
                keys += ["\x1b[B"]
            if mode == "right":
                keys += ["\x1b[A"]
            keys += ["\r"]
            if mode in ("undo", "redo"):
                keys += ["\x1a"]
            if mode == "redo":
                keys += ["\x19"]
            if mode == "back":
                keys += select + ["/", "Delete Cells", "\r", "\r"]
            for key in keys + ["\x13"]:
                p.send(key)
            p.expect_exact("Saved")
            p.send("\x11")
            p.expect(pexpect.EOF)
        assert p.exitstatus == 0, path
        print(path, flush=True)
