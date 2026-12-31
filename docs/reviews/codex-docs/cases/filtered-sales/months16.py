import json, shutil, subprocess, pexpect
from zipfile import ZipFile
from xml.etree import ElementTree as ET
import dnacalc as d

with d.Engine() as engine:
    b = engine.new_workbook()
    b["A1:C2"] = [["Jan","Draft","Feb"],[150,200,65]]
    b.application.get("Range","B1").EntireColumn.Hidden = True
    b["D1"] = "Both"
    b["D2"] = "=A2+C2"
    b.save("months.xlsx")

for name,extra in [("extend",[]),("limit",["\x1b;"])]:
    path = name+".xlsx"
    shutil.copyfile("months.xlsx",path)
    with pexpect.spawn("dnacalc",["tui",path],dimensions=(24,110),timeout=8,encoding="utf8") as p:
        p.expect("keys")
        for key in ["\x1b[B", "\x1b[1;2C"] + extra + ["160","\t","90","\r","\x13"]:
            p.send(key)
        p.expect("Saved")
        p.send("\x11")
        p.expect(pexpect.EOF)
    assert p.exitstatus==0
    print(subprocess.check_output(["dnacalc","text",path],text=True))
    assert json.loads(subprocess.check_output(["dnacalc","diff",path,"--json"]))["matched"]==1
    with ZipFile(path) as z:
        xml = ET.fromstring(z.read("xl/worksheets/sheet1.xml"))
        assert xml.find('.//{*}col[@min="2"]').get("hidden")=="1"
