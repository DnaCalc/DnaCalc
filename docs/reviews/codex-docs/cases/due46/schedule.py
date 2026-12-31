"""Check all 365 dates by copying A1:A365 into B1:B365 in private terminals."""
import base64
from collections import Counter
from datetime import date, timedelta
import pexpect
import shutil
import time
from dnacalc import Engine

def term(file):
    return pexpect.spawn("dnacalc", ["tui", file, "--locale", loc],
                         dimensions=(26,126), encoding="utf8", timeout=30)

def finish(p):
    p.send("\x13")
    p.expect_exact("Saved")
    p.send("\x11")
    p.expect(pexpect.EOF)

start = date(2027,1,1)
days = [start + timedelta(days=i) for i in range(365)]
epoch = date(1899,12,30)
with Engine() as e:
    b = e.new_workbook()
    b["A1:A365"] = days
    b.application.get("Range","A1:B365").ColumnWidth = 20
    b.application.get("Range","A1:B365").NumberFormat = "yyyy-mm-dd"
    b.save("calendar.xlsx")

for loc in ["ja-JP", "ko-KR", "en-US"]:
    for tag in ["short", "internal", "iso"]:
        path = "calendar-"+loc+"-"+tag+".xlsx"
        shutil.copyfile("calendar.xlsx", path)
        with term(path) as src:
            src.expect_exact("F1 keys")
            for k in ["\x07", "A1:A365", "\r"]:
                src.send(k)
            if tag != "iso":
                for k in ["/", "Apply Date Format", "\r"]:
                    src.send(k)
            src.send("\x03")
            src.expect(r"\x1b\]52;c;([A-Za-z0-9+/=]+)[\x07\x1b]")
            dates = base64.b64decode(src.match[1]).decode()
            assert len(dates.splitlines()) == 365
            if tag == "internal":
                src.send("\x1b[C")
                src.send("\x16")
            src.send("\x1b")
            time.sleep(.25)
            finish(src)
        assert src.exitstatus == 0
        if tag != "internal":
            with term(path) as dst:
                dst.expect_exact("F1 keys")
                dst.send("\x1b[1;5H\x1b[C")
                dst.send("\x1b[200~"+dates+"\x1b[201~")
                finish(dst)
            assert dst.exitstatus == 0
        with Engine(locale=loc) as e:
            b = e.open_workbook(path)
            counts = Counter()
            for day, (source, value) in zip(days, b["A1:B365"]):
                assert source == (day-epoch).days
                actual = epoch + timedelta(days=value)
                if actual == day:
                    counts["correct"] += 1
                elif actual.month == day.month and actual.day == 27 and actual.year%100 == day.day:
                    counts["swapped"] += 1
                else:
                    counts["other"] += 1
            print(loc, tag, counts, flush=True)
