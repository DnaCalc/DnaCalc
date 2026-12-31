from io import StringIO
from pathlib import Path
from shutil import copyfile
import json, pexpect, re, subprocess, time
from zipfile import ZipFile
from xml.etree import ElementTree as ET

def cli(*args):
    return subprocess.run(["dnacalc", *args, "--json"], capture_output=True, text=True)

print(cli("skin", "validate", "limit.json", "--workbook", "limit.xlsx").stdout)
for tag, amount, years in [("over","275000","20"), ("allowed","125000","15"),
                           ("normal","250000","25"), ("alone","350000","30")]:
    book = tag + ".xlsx"
    copyfile("limit.xlsx", book)
    log = StringIO()
    t = pexpect.spawn("dnacalc", ["tui", book, "--app"], dimensions=(30,120),
                      encoding="utf8", timeout=15)
    t.logfile_read = log
    try:
        t.expect("Tab next")
        keys = ["\t", amount, "\x1b[B", "\x1b[B", years, "\r", "\x1b[F", "\x1b[Z", "\r"]
        for key in keys:
            t.send(key)
            time.sleep(.12)
        time.sleep(.25)
        t.send("\x13")
        t.expect("Saved")
        t.send("\x11")
        t.expect(pexpect.EOF)
    finally:
        t.close()
    assert t.exitstatus == 0
    plain = re.sub(r"\x1b(?:\[[0-9;?<>:]*[a-zA-Z]|\]0;[^\x07]*\x07)", "", log.getvalue())
    print(tag, "validation warning", "validation" in plain.lower())
    with ZipFile(book) as z:
        root = ET.fromstring(z.read("xl/worksheets/sheet1.xml"))
        cells = {c.get("r"):c.findtext("{*}v") for c in root.findall(".//{*}c")}
        print([cells[k] for k in ["B1","B3","B4","F1"]])
        print([(v.get("sqref"),v.findtext("{*}formula1")) for v in root.findall(".//{*}dataValidation")])
    diff = json.loads(cli("diff",book).stdout)
    print("matched",diff["matched"],"of",diff["formula_cells"])
    for i, pairs in enumerate([["B1",amount,"B3",years], ["B3",years,"B1",amount]]):
        file = f"{tag}-cli{i}.xlsx"
        assert not Path(file).exists()
        write = cli("set","limit.xlsx",*pairs,"--out",file)
        print("set",pairs,write.returncode,Path(file).exists())
