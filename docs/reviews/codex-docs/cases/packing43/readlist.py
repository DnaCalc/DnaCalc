"""Drive the released terminal with Page Down. Check the whole list at a second height."""
import pexpect
import re

for tag in ["single", "split", "body"]:
    for height in [24, 220]:
        with pexpect.spawn("dnacalc", ["tui", tag + ".xlsx", "--app"],
                           dimensions=(height, 110), timeout=12, encoding="utf8") as app:
            app.expect_exact("F1 keys")
            output = app.before
            for i in range(14 if height == 24 else 1):
                app.send("\x1b[6~")
            app.send("\x11")
            app.expect(pexpect.EOF)
            output += app.before
        assert app.exitstatus == 0
        plain = re.sub(r"\x1b\[[0-9;?]*[a-zA-Z]", "", output)
        print(tag, height, "HOLD" in plain, "and 1 more rows" in plain)
        assert ("and 1 more rows" in plain) == (tag == "single")
        assert ("HOLD" in plain) == (tag != "single")
        if height == 220:
            assert plain.count("Send") == 199
            print(plain[plain.rfind("Send")-20:][:72])
