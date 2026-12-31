import pexpect
import re

for options in [[], ["--app"]]:
    terminal = pexpect.spawn("dnacalc", ["tui", "summary.xlsx"] + options,
                             dimensions=(24, 110), timeout=12, encoding="utf-8")
    try:
        terminal.expect("F1 keys")
        print("App" if options else "Grid",
              re.findall(r"North|South|150|200|65|215|Total", re.sub(
                  r"\x1b\[[0-9;?]*[a-zA-Z]", " ", terminal.before)))
        terminal.send("\x11")
        terminal.expect(pexpect.EOF)
    finally:
        terminal.close()
    print("exit", terminal.exitstatus)
