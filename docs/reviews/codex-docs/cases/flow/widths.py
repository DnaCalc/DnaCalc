"""Read only the released runner's output to private terminals."""
import pexpect
import re

for width in (64, 80):
    terminal = pexpect.spawn("dnacalc", ["tui", "flow.xlsx", "--app"],
                             dimensions=(24, width), timeout=12, encoding="utf-8")
    try:
        terminal.expect("F1 keys")
        start = terminal.before
        amount = re.search(r"USD [0-9,.]+-?", start)
        print(width, amount.group() if amount else "no cash flow shown")
        terminal.send("\x11")
        terminal.expect(pexpect.EOF)
    finally:
        terminal.close()
    print("exit", terminal.exitstatus)
