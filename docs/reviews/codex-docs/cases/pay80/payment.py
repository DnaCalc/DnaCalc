"""Use the same page for a numeric name and a name that points to a number."""
from dnacalc import Engine
from pathlib import Path
import json
import subprocess
from zipfile import ZipFile, ZIP_DEFLATED


def make(kind, mode):
    key = kind + "-" + mode
    with Engine() as engine:
        book = engine.new_workbook()
        book["A1:A6"] = ["Invoice", "Received", "Dispatch", "Still due", "Numeric", "After VALUE"]
        book["B1"] = 2000
        book["D2"] = 0
        app = book.application
        definition = "=0" if kind == "amount" else "=Sheet1!$D$2"
        app.ActiveWorkbook.Names.call("Add", "Deposit", definition)
        book["B2"] = "=Deposit"
        book["B3"] = '=IF(Deposit>=B1,"RELEASE","HOLD")'
        book["B4"] = "=B1-Deposit"
        book["B5"] = "=ISNUMBER(Deposit)"
        book["B6"] = '=IF(VALUE(Deposit)>=B1,"RELEASE","HOLD")'
        sheet = app.ActiveSheet
        sheet.get("Range", "A1:B6").ColumnWidth = 18
        sheet.PageSetup.PrintArea = "A1:B6"
        book.calculate(True)
        book.save(key + "-raw.xlsx")
    pairs = json.loads(subprocess.check_output([
        "dnacalc", "skin", "bind", key + "-raw.xlsx", "Deposit", "Sheet1!B1",
        "Sheet1!B3", "Sheet1!B4", "--out", key + "-bound.xlsx", "--json"]))["anchors"]
    parts = []
    for addr, label in zip(["Deposit", "Sheet1!B1", "Sheet1!B3", "Sheet1!B4"],
                           ["Received", "Invoice", "Dispatch", "Balance"]):
        pair = next(p for p in pairs if p["address"] == addr)
        parts.append(dict(kind="part", id=label.lower(), component="input" if addr == "Deposit" else "value",
                          props={"label": label}, bind={"value": pair}))
    doc = dict(schema="dna.page/1", title="Release order", input=mode,
               root=dict(kind="stack", children=parts))
    text = json.dumps(doc, indent=2)
    Path(key + ".json").write_text(text)
    with ZipFile(key + "-bound.xlsx") as z, ZipFile(key + ".xlsx", "w", ZIP_DEFLATED) as out:
        for name in z.namelist():
            data = z.read(name)
            if name == "customXml/item1.xml":
                decl = '<decls><decl id="00000000-0000-0000-0000-000041505001" view="app" schema="1">'
                data = data.replace(b"</dnaViews>", (decl + text + "</decl></decls></dnaViews>").encode())
            out.writestr(name, data)
    subprocess.run(["dnacalc", "skin", "validate", key + ".json", "--workbook", key + ".xlsx"], check=True)


for kind in ("amount", "cell"):
    for mode in ("live", "batched"):
        make(kind, mode)
