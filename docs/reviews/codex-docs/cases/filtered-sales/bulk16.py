import json, shutil, subprocess, pexpect
from zipfile import ZipFile
from xml.etree import ElementTree as ET

for action, entry in [("set",["120","\x1b[13;5u"]), ("clear",["\x1b[3~"])]:
    for scope, extra in [("range",[]),("north",["\x1b;"])]:
        path=action+"-"+scope+".xlsx"
        shutil.copyfile("visible.xlsx",path)
        with pexpect.spawn("dnacalc",["tui",path],dimensions=(24,110),timeout=8,encoding="utf8") as p:
            p.expect("keys")
            for key in ["\x1b[C","\x1b[B","\x1b[1;2B"]+extra+entry+["\x13"]:
                p.send(key)
            p.expect("Saved")
            p.send("\x11")
            p.expect(pexpect.EOF)
        assert p.exitstatus==0
        with ZipFile(path) as z:
            xml=ET.fromstring(z.read("xl/worksheets/sheet1.xml"))
            assert xml.find('.//{*}row[@r="3"]').get("hidden")=="1"
            values={c.get("r"):c.findtext("{*}v") for c in xml.findall(".//{*}c")}
            print(path,[values.get(c) for c in ["B2","B3","B4","B5"]])
        assert json.loads(subprocess.check_output(["dnacalc","diff",path,"--json"]))["matched"]==1
