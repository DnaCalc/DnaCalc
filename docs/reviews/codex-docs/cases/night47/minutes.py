"""Test every minute of the day by copying A1:A1440 into B1:B1440."""
import base64
import math
import pexpect
import shutil
import time
from dnacalc import Engine

with Engine() as engine:
    b = engine.new_workbook()
    b["A1:A1440"] = [minute/1440 for minute in range(1440)]
    b.application.get("Range","A1:B1440").NumberFormat = "hh:mm"
    b.application.get("Range","A1:B1440").ColumnWidth = 14
    b["C1"] = "=COUNT(B1:B1440)"
    b.calculate(True)
    b.save("clock.xlsx")

def terminal(path, region):
    return pexpect.spawn("dnacalc", ["tui", path, "--locale", region],
                         dimensions=(24,120), encoding="utf8", timeout=45)

for region, route in [("fi-FI","text"),("fi-FI","internal"),
                       ("fi-FI","colon"),("en-US","text")]:
    path = region+"-"+route+".xlsx"
    shutil.copyfile("clock.xlsx", path)
    with terminal(path, region) as term:
        term.expect_exact("F1 keys")
        for key in ["\x07","A1:A1440","\r","\x03"]:
            term.send(key)
        term.expect(r"\x1b\]52;c;([A-Za-z0-9+/=]+)[\x07\x1b]")
        clip = base64.b64decode(term.match[1]).decode()
        sep = "." if region == "fi-FI" else ":"
        assert clip.splitlines() == [f"{i//60:02}{sep}{i%60:02}" for i in range(1440)]
        if route == "internal":
            term.send("\x1b[C")
            term.send("\x16")
        else:
            term.send("\x1b")
            time.sleep(.25)
            term.send("\x1b[1;5H\x1b[C")
            if route == "colon":
                clip = clip.replace(".",":")
            term.send("\x1b[200~"+clip+"\x1b[201~")
        term.send("\x13")
        term.expect_exact("Saved")
        term.send("\x11")
        term.expect(pexpect.EOF)
    assert term.exitstatus == 0
    with Engine(locale=region) as engine:
        b = engine.open_workbook(path)
        b.calculate(True)
        data = b["A1:B1440"]
        assert len(data)==1440
        correct = 0
        for i, (start, copied) in enumerate(data):
            assert abs(start*1440-i)<1e-7
            if isinstance(copied,float) and math.isclose(start,copied,abs_tol=1e-12):
                correct += 1
        print(path,"numeric", b["C1"], "unchanged", correct, "sample", data[1365],flush=True)
