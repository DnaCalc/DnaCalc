"""Run beside North.xlsx and South.xlsx with pexpect and the released CLI on PATH."""
from io import StringIO
import pexpect
import re
import shutil

for name,branch,restrict,undo in [
    ("south-clear","South",True,False),
    ("north-clear","North",True,False),
    ("visible","South",False,False),
    ("restore","South",True,True)
]:
    output = name+".xlsx"
    shutil.copyfile(branch+".xlsx",output)
    log = StringIO()
    with pexpect.spawn("dnacalc",["tui",output,"--locale","en-US"],
                       dimensions=(26,126),encoding="utf8",timeout=15) as t:
        t.logfile_read = log
        t.delaybeforesend = .15
        t.expect("F1 keys")
        keys = ["\x07","B2:B4","\r","\x1b;"]
        if restrict:
            keys += ["/","Select Constants","\r"]
        keys += ["\x1b[3~"]
        if undo:
            keys += ["\x1a"]
        for key in keys:
            t.send(key)
        t.send("\x13")
        t.expect("Saved")
        t.send("\x11")
        t.expect(pexpect.EOF)
    assert t.exitstatus == 0
    text = re.sub(r"\x1b(?:\[[0-9;?<>:]*[a-zA-Z]|\]0;[^\x07]*\x07)", "",log.getvalue())
    print(name, "13 selected" if re.search(r"Count:\s*13\s*Sum:\s*690",text) else "saved")
