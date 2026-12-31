"""Check the terminal amount without typing or saving."""
import re
import pexpect

for options, expected in [([], "30,00"), (["--locale", "de-DE"], "30,00"),
                          (["--locale", "en-US"], "30,000.00")]:
    args = ["tui", "book.xlsx"] + options
    with pexpect.spawn("dnacalc", args, dimensions=(24, 110), timeout=10, encoding="utf8") as term:
        term.expect("keys")
        display = re.sub(r"\x1b\[[0-?]*[ -/]*[@-~]", "", term.before)
        text = re.sub(r"\s+", "", display)
        print(options, text[text.find("Amount"):text.find("Checks")])
        term.send("\x11")
        term.expect(pexpect.EOF)
        term.close()
        assert term.exitstatus == 0
        assert "Amount(EUR)" + expected + "6Checks" in text, text[:260]
