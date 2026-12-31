"""Check the terminal's palette beside fees.xlsx. Needs Python 3 and pexpect."""
import pexpect
import re
from io import StringIO

def screen(t,output):
    try:
        while True:
            t.read_nonblocking(65536,timeout=.3)
    except pexpect.TIMEOUT:
        pass
    cells = [[" "]*126 for _ in range(28)]
    for row,col,text in re.findall(r"\x1b\[(\d+);(\d+)H(.*?)(?=\x1b\[\d+;\d+H|$)",output.getvalue(),re.S):
        text = re.sub(r"\x1b(?:\[[0-9;?<>:]*[a-zA-Z]|\]0;[^\x07]*\x07)", "",text)
        start = int(col)-1
        cells[int(row)-1][start:start+len(text)] = text
    return ["".join(line).rstrip() for line in cells]

for term in ["Go To Special","Select Blanks","Blanks","Special","Select Constants","Select Formulas","Go To"]:
    with pexpect.spawn("dnacalc",["tui","fees.xlsx","--locale","en-US"],
                       dimensions=(28,126),encoding="utf8",timeout=15) as t:
        output = StringIO()
        t.logfile_read = output
        t.expect("F1 keys")
        t.delaybeforesend = .12
        for key in ["\x07","B2:B5","\r","/",term]:
            t.send(key)
        lines = screen(t,output)
        print(term,[s.strip() for s in lines if "│" in s and s.strip(" │")],flush=True)
        if term in ["Select Constants","Select Formulas","Go To"]:
            t.send("\r")
            print("After Enter",screen(t,output)[0],flush=True)
        t.send("\x1b")
        t.send("\x11")
        t.expect(pexpect.EOF)
    assert t.exitstatus == 0
