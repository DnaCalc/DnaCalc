import pexpect,shutil,re
from zipfile import ZipFile
from xml.etree import ElementTree as ET

def session(file,keys=()):
    t=pexpect.spawn("dnacalc",["tui",file],dimensions=(24,110),timeout=12,encoding="utf8")
    try:
        t.expect("F1 keys")
        print(file,"opens with",re.sub(r"\x1b(?:\[[0-9;?<>]*[a-zA-Z]|\]0;[^\x07]*\x07)","",t.before)[:60])
        for key in keys:
            t.send(key)
        if keys:
            t.send("\x13")
            t.expect("Saved")
        t.send("\x11")
        t.expect(pexpect.EOF)
    finally:
        t.close()
    assert t.exitstatus==0

for src,dest,key,price in [("estimate","tui-approved","\x1b[6;5~","160"),
                            ("approved","tui-estimate","\x1b[5;5~","110")]:
    file=dest+".xlsx"
    shutil.copyfile(src+".xlsx",file)
    session(file,[key,"\x1b[B","\x1b[C",price,"\r"])
    with ZipFile(file) as z:
        print("Stored activeTab",ET.fromstring(z.read("xl/workbook.xml")).find(".//{*}workbookView").get("activeTab"))
    session(file)
