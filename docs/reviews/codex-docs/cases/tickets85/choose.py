"""Open the same three ticket lists at A3 and filter by that ticket or depot."""
from io import StringIO
import json
import pexpect
import shutil
import subprocess

for name in ("rule", "direct", "text"):
    for ref in ("A3", "B3"):
        file = f"filter-{name}-{ref}.xlsx"
        shutil.copyfile(name + ".xlsx", file)
        log = StringIO()
        with pexpect.spawn("dnacalc", ["tui", file, "--locale", "en-US"], dimensions=(26, 126),
                           encoding="utf8", timeout=15) as term:
            term.logfile_read = log
            term.expect_exact("F1 keys")
            assert "South-101" in log.getvalue()
            for key in ["\x07", ref, "\r", "/", "Filter by Selected Cell's Value", "\r", "\x13"]:
                term.send(key)
            term.expect_exact("Saved")
            term.send("\x11")
            term.expect(pexpect.EOF)
        assert term.exitstatus == 0
        result = json.loads(subprocess.check_output(["dnacalc", "get", file, "D7", "--json"]))
        print(file, result["cells"][0]["value"]["value"], flush=True)
