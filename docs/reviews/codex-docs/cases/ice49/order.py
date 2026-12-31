"""Create two order forms using the XLOOKUP example and a third product."""
from pathlib import Path
from zipfile import ZipFile, ZIP_DEFLATED
import json
import subprocess
from dnacalc import Engine

with Engine() as engine:
    book = engine.new_workbook()
    book["A1:B4"] = [["Item", "Bread"], ["Cases", 100], ["Price", None], ["Bill", None]]
    book["D1:E4"] = [["Product", "Unit price"], ["Bread", 18.50], ["Milk", 21.99], ["Ice", 5]]
    book["B3"] = "=XLOOKUP(B1,D2:D4,E2:E4)"
    book["B4"] = "=B2*B3"
    sheet = book.application.ActiveSheet
    sheet.get("Range", "A1:E4").ColumnWidth = 18
    sheet.get("Range", "B3:B4").NumberFormat = "0.00"
    rule = sheet.get("Range", "B1").Validation
    rule.call("Add", 3, 1, 1, "=$D$2:$D$4")
    rule.IgnoreBlank = False
    sheet.PageSetup.PrintArea = "A1:B4"
    book.calculate(True)
    book.save("charges.xlsx")

pairs = json.loads(subprocess.check_output([
    "dnacalc", "skin", "bind", "charges.xlsx", "Sheet1!B1", "Sheet1!B3", "Sheet1!B4",
    "--out", "bound.xlsx", "--json"]))["anchors"]
parts = []
for label, kind, pair in zip(["Item", "Price", "Bill"], ["input", "value", "value"], pairs):
    parts.append(dict(kind="part", id=label.lower(), component=kind,
                      props={"label": label}, bind={"value": pair}))
for mode in ["live", "batched"]:
    page = dict(schema="dna.page/1", title="Order", input=mode,
                root=dict(kind="stack", children=parts))
    body = json.dumps(page, indent=2)
    Path(mode + ".json").write_text(body)
    with ZipFile("bound.xlsx") as src, ZipFile(mode + ".xlsx", "w", ZIP_DEFLATED) as dst:
        for name in src.namelist():
            content = src.read(name)
            if name == "customXml/item1.xml":
                decl = '<decls><decl id="00000000-0000-0000-0000-000041505001" view="app" schema="1">'
                content = content.replace(b"</dnaViews>", (decl + body + "</decl></decls></dnaViews>").encode())
            dst.writestr(name, content)
