from io import StringIO
from pathlib import Path
import pexpect
import re
import shutil
import time

for kind in ("stop", "warning", "information"):
    for quantity in ("10", "6"):
        file = kind + "-" + quantity + ".xlsx"
        shutil.copyfile(kind + ".xlsx", file)
        log = StringIO()
        with pexpect.spawn("dnacalc", ["tui", file, "--locale", "en-US"],
                           dimensions=(26, 126), encoding="utf8", timeout=15) as term:
            term.logfile_read = log
            term.expect_exact("F1 keys")
            for key in ("\x1b[C", "\x1b[B", quantity, "\r"):
                term.send(key)
            time.sleep(1)
            term.send("\x1b")
            time.sleep(.25)
            term.send("\x13")
            term.expect_exact("Saved")
            term.send("\x11")
            term.expect(pexpect.EOF)
        assert term.exitstatus == 0
        text = re.sub(r"\x1b\[[0-9;?<>:]*[a-zA-Z]|\s+", "", log.getvalue())
        print(file, "prompt" if "Confirmbackorder" in text else "no prompt")
        Path(file + ".log").write_text(log.getvalue())
