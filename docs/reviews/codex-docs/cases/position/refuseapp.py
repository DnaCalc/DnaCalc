from io import StringIO
import pexpect, re, shutil, subprocess, time

# Reconstruct the printable rows from these ASCII-only screens and their updates.
def show(log):
    rows = [[" "]*110 for _ in range(24)]
    text = re.sub(r"\x1b\]0;[^\x07]*\x07","",log.getvalue())
    r=c=0
    for match in re.finditer(r"\x1b\[([0-9;?<>:]*)([a-zA-Z])|([ -~]+)",text):
        arg,action,words = match.groups()
        if action=="H":
            r,c = [int(x)-1 for x in arg.split(";")] if arg else [0,0]
        elif words:
            for ch in words:
                if 0<=r<24 and 0<=c<110: rows[r][c]=ch
                c+=1
    for row in rows:
        line="".join(row).strip()
        if line: print(line)

for src,dest,key in [("cost","shown",""), ("cost2","separate","")]:
    name=dest+".xlsx"
    shutil.copyfile(src+".xlsx",name)
    subprocess.run(["dnacalc","skin","validate",src+".json","--workbook",name],
                   check=True,stdout=subprocess.DEVNULL)
    t=pexpect.spawn("dnacalc",["tui",name,"--app"],dimensions=(24,110),encoding="utf8",timeout=12)
    log=StringIO()
    t.logfile_read=log
    try:
        t.expect("Tab next|F1 keys")
        t.send("3")
        time.sleep(.2)
        t.send("\r")
        time.sleep(.35)
        if key: t.send(key)
        try:
            stop=time.monotonic()+1
            while time.monotonic()<stop: t.read_nonblocking(65536,timeout=.45)
        except pexpect.TIMEOUT: pass
        print(dest)
        show(log)
        t.send("\x13")
        t.expect("Saved")
        t.send("\x11")
        t.expect(pexpect.EOF)
    finally:
        t.close()
    assert t.exitstatus == 0
    lines=subprocess.check_output(["dnacalc","text",name],text=True)
    print([line for line in lines.splitlines() if line.startswith(("Sheet1!B2 ","Sheet1!C2 "))])
