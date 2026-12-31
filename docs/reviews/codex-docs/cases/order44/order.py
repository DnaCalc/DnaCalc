"""Create one validated order with the guide's two products and prices."""
from pathlib import Path
import json
import subprocess
from zipfile import ZipFile, ZIP_DEFLATED
from dnacalc import Engine

with Engine() as engine:
    book = engine.new_workbook()
    book["A1:D1"] = [["Item", "Cases", "Price", "Bill"]]
    book["F1:G3"] = [["Item", "Price"], ["Bread", 18.50], ["Milk", 21.99]]
    book["A2:B2"] = [["Milk", 100]]
    book["C2"] = "=XLOOKUP(A2,F2:F3,G2:G3)"
    book["D2"] = "=B2*C2"
    sheet = book.application.ActiveSheet
    sheet.get("Range", "A1:G3").ColumnWidth = 14
    sheet.get("Range", "C2:D2").NumberFormat = "0.00"
    rule = sheet.get("Range", "A2").Validation
    rule.call("Add", 3, 1, 1, "=$F$2:$F$3")
    rule.IgnoreBlank = False
    sheet.PageSetup.PrintArea = "A1:D2"
    book.calculate(True)
    book.save("order.xlsx")

anchors = json.loads(subprocess.check_output([
    "dnacalc", "skin", "bind", "order.xlsx", "Sheet1!A2", "Sheet1!D2",
    "--out", "bound.xlsx", "--json"]))["anchors"]
parts = []
for label, kind, pair in zip(["Item", "Bill"], ["input", "value"], anchors):
    parts.append(dict(kind="part", id=label.lower(), component=kind,
                      props={"label": label}, bind={"value": pair}))
page = dict(schema="dna.page/1", title="Order", input="live",
            root=dict(kind="stack", children=parts))
body = json.dumps(page, indent=2)
Path("order.json").write_text(body)
with ZipFile("bound.xlsx") as src, ZipFile("shop.xlsx", "w", ZIP_DEFLATED) as dst:
    for name in src.namelist():
        content = src.read(name)
        if name == "customXml/item1.xml":
            decl = '<decls><decl id="00000000-0000-0000-0000-000041505001" view="app" schema="1">'
            content = content.replace(b"</dnaViews>", (decl + body + "</decl></decls></dnaViews>").encode())
        dst.writestr(name, content)
