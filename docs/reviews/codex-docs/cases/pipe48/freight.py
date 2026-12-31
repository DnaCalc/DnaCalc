"""Make a dispatch form with surcharges for two large pipe sizes."""
from pathlib import Path
from zipfile import ZipFile, ZIP_DEFLATED
import json
import subprocess
from dnacalc import Engine

with Engine() as engine:
    book = engine.new_workbook()
    book["A1:B4"] = [["Item", "Cable"], ["Base", 85], ["Handling", None], ["Freight", None]]
    book["D1:E3"] = [["Large item", "Extra"], ['Pipe 2"', 290], ["Pipe 50 mm", 290]]
    book["B3"] = "=XLOOKUP(B1,D2:D3,E2:E3,0)"
    book["B4"] = "=SUM(B2:B3)"
    sheet = book.application.ActiveSheet
    sheet.get("Range", "A1:E4").ColumnWidth = 18
    sheet.PageSetup.PrintArea = "A1:B4"
    book.calculate(True)
    book.save("charges.xlsx")

pairs = json.loads(subprocess.check_output([
    "dnacalc", "skin", "bind", "charges.xlsx", "Sheet1!B1", "Sheet1!B3", "Sheet1!B4",
    "--out", "bound.xlsx", "--json"]))["anchors"]
parts = []
for label, kind, pair in zip(["Item", "Handling", "Freight"], ["input", "value", "value"], pairs):
    parts.append(dict(kind="part", id=label.lower(), component=kind,
                      props={"label": label}, bind={"value": pair}))
for mode in ["live", "batched"]:
    page = dict(schema="dna.page/1", title="Dispatch", input=mode,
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
