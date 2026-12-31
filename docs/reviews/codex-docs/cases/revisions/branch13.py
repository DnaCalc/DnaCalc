from io import StringIO
from shutil import copyfile
import pexpect,re,subprocess,time
from zipfile import ZipFile
from xml.etree import ElementTree as ET

right,left,down,extend,visible="\x1b[C","\x1b[D","\x1b[B","\x1b[1;2B","\x1b;"
copy,paste,esc="\x03","\x16","\x1b"
first=[right,right,down]
both=first+[extend,visible,copy,left]
for mode,keys in [
    ("together",both+[paste]),
    ("split",both+[extend,visible,paste]),
    ("each",first+[copy,left,paste,esc,right,down,copy,left,paste])
]:
    book=mode+".xlsx"
    copyfile("budget.xlsx",book)
    t=pexpect.spawn("dnacalc",["tui",book],dimensions=(24,126),encoding="utf8",timeout=10)
    log=StringIO()
    t.logfile_read=log
    try:
        t.expect("F1 keys")
        for key in keys: t.send(key)
        time.sleep(.35)
        t.send(esc)
        time.sleep(.2)
        t.send("\x13")
        t.expect("Saved")
        t.send("\x11")
        t.expect(pexpect.EOF)
    finally:
        t.close()
    assert t.exitstatus==0
    output=re.sub(r"\x1b(?:\[[0-9;?<>]*[a-zA-Z]|\][^\x07]*\x07)","",log.getvalue())
    print(mode,"overwrite prompt",bool(re.search("overwrite|replace|review paste",output,re.I)))
    with ZipFile(book) as z:
        sheet=ET.fromstring(z.read("xl/worksheets/sheet1.xml"))
        assert sheet.find('.//{*}row[@r="3"]').get("hidden")=="1"
    text=subprocess.check_output(["dnacalc","text",book],text=True)
    print([s for s in text.splitlines() if re.match(r"Sheet1!B[2-5] ",s)])
    subprocess.run(["dnacalc","diff",book,"--json"],check=True,stdout=subprocess.DEVNULL)
