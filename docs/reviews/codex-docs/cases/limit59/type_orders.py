import shutil
import pexpect

for shape in ("grow", "ready", "range"):
    for kind in ("custom", "whole"):
        for edit in (["5", "6", "retry", "correct"] if shape == "grow" else ["5", "6"]):
            file = f"grid-{shape}-{kind}-{edit}.xlsx"
            shutil.copyfile(f"{shape}-{kind}.xlsx", file)
            with pexpect.spawn("dnacalc", ["tui", file, "--locale", "en-US"],
                               dimensions=(26, 126), encoding="utf8", timeout=15) as term:
                term.expect_exact("F1 keys")
                term.delaybeforesend = 0.07
                term.send("\x1b[B" * 4)
                term.send("5" if edit == "5" else "6")
                term.send("\r")
                if edit in ("retry", "correct"):
                    term.send("\x1b[A")
                    term.send("6" if edit == "retry" else "5")
                    term.send("\r")
                term.send("\x1b")
                term.send("\x13")
                term.expect_exact("Saved")
                text = term.before
                term.send("\x11")
                term.expect(pexpect.EOF)
            assert term.exitstatus == 0
            print(file, "Too" in text)
