import pexpect
from shutil import copyfile

for name in ("copy", "cell", "prefix", "older", "custom", "missing"):
    for count in ("6", "10", "20", "21"):
        file = f"tui-{name}-{count}.xlsx"
        copyfile(name + ".xlsx", file)
        with pexpect.spawn("dnacalc", ["tui", file, "--locale", "en-US"],
                           dimensions=(26,126), encoding="utf8", timeout=12) as p:
            p.expect_exact("F1 keys")
            p.delaybeforesend = 0.075
            for key in ["\x1b[C"*4+"\x1b[B", count, "\r", "\x1b", "\x13"]:
                p.send(key)
            p.expect_exact("Saved")
            print(file, "Over limit" in p.before, "unavailable" in p.before, flush=True)
            p.send("\x11")
            p.expect(pexpect.EOF)
        assert p.exitstatus == 0
