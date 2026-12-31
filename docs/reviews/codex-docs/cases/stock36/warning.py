"""Repeat the paste test with a colour warning in place of the Stop rule."""
from pathlib import Path
from xml.etree import ElementTree as ET
from zipfile import ZipFile, ZIP_DEFLATED
import pexpect
import shutil
import subprocess

style = '<dxfs count="1"><dxf><fill><patternFill><bgColor rgb="FFFF2222"/></patternFill></fill></dxf></dxfs>'
rule = ('<conditionalFormatting sqref="B2:B4"><cfRule type="expression" dxfId="0" priority="1">'
        '<formula>B2&gt;C2</formula></cfRule></conditionalFormatting>')
with ZipFile("stock.xlsx") as source, ZipFile("warn.xlsx","w",ZIP_DEFLATED) as out:
    for name in source.namelist():
        data = source.read(name)
        if name == "xl/styles.xml":
            data = data.replace(b"</styleSheet>",style.encode()+b"</styleSheet>")
        if name == "xl/worksheets/sheet1.xml":
            data = data.split(b"<dataValidations")[0]+rule.encode()+b"</worksheet>"
        out.writestr(name,data)
subprocess.check_call(["dnacalc","set","warn.xlsx","B2","10","--out","short.xlsx"])

for name,keys in [("down",["\x16"]),("across",["/","Paste Transpose","\r"])]:
    file = name+".xlsx"
    shutil.copyfile("short.xlsx",file)
    with pexpect.spawn("dnacalc",["tui",file,"--locale","en-US"],dimensions=(26,126),
                       encoding="utf8",timeout=20) as term:
        term.expect_exact("F1 keys")
        for key in ["\x1b[1;2C"*4,"\x1b[1;2B"*4,"\x03","\x1b[1;5H","\x1b[B"*6]+keys+["\x1b","\x13"]:
            term.send(key)
        term.expect_exact("Saved")
        term.send("\x11")
        term.expect(pexpect.EOF)
    assert term.exitstatus == 0
    with ZipFile(file) as z:
        page = ET.fromstring(z.read("xl/worksheets/sheet1.xml"))
        print(name,[(r.get("sqref"),r.findtext(".//{*}formula")) for r in page.findall(".//{*}conditionalFormatting")])
    subprocess.check_call(["dnacalc","diff",file])
    subprocess.check_call(["dnacalc","print",file,"--out",name+".png","--dpi","110"])
