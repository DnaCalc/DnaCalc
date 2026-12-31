"""Repeat the CLI entries in separate terminal sessions."""
import pexpect
from shutil import copyfile

for name in ("bill", "custom", "rounded", "addition"):
    for amount in ("114.99", "115", "115.00", "115.01"):
        file = f"tui-{name}-{amount}.xlsx"
        copyfile(name + ".xlsx", file)
        with pexpect.spawn("dnacalc", ["tui", file, "--locale", "en-US"],
                           dimensions=(26,126), encoding="utf8", timeout=12) as p:
            p.expect_exact("F1 keys")
            p.delaybeforesend = 0.07
            for key in ["\x1b[C"*3 + "\x1b[B", amount, "\r", "\x1b", "\x13"]:
                p.send(key)
            p.expect_exact("Saved")
            print(file, "Payment:" in p.before and "Over" in p.before and "bill" in p.before, flush=True)
            p.send("\x11")
            p.expect(pexpect.EOF)
        assert p.exitstatus == 0
