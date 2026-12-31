"""Make opposite statements and a control with an explicit minus sign."""
import json
import subprocess
from pathlib import Path
from zipfile import ZipFile, ZIP_DEFLATED
from dnacalc import Engine

for tag, sales, fmt in [
    ("loss", [1200, 1400], "0.00;[Red]0.00"),
    ("gain", [2000, 1800], "0.00;[Red]0.00"),
    ("minus", [1200, 1400], "0.00;[Red]-0.00")
]:
    with Engine() as engine:
        book = engine.new_workbook()
        book["A1:D1"] = [["Month", "Net", "Sales", "Costs"]]
        book["A2:A4"] = ["January", "February", "Total"]
        book["C2:C3"] = sales
        book["D2:D3"] = [1600, 1600]
        book["B2"] = "=C2-D2"
        book["B3"] = "=C3-D3"
        book["B4"] = "=SUM(B2:B3)"
        app = book.application
        app.get("Range", "A1:D4").ColumnWidth = 16
        app.get("Range", "B2:B4").NumberFormat = fmt
        book.calculate(True)
        book.save("base.xlsx")

    reply = subprocess.check_output(["dnacalc", "skin", "bind", "base.xlsx",
        "Sheet1!B4", "Sheet1!A1:B4", "--out", "bound.xlsx", "--json"])
    total, rows = json.loads(reply)["anchors"]
    parts = [
        dict(kind="part", id="net", component="value", props={"label": "Net result"},
             bind={"value": total}),
        dict(kind="part", id="summary", component="rich-prose",
             props={"text": "The net result is {=amount}."}, bind={"amount": total}),
        dict(kind="part", id="periods", component="data-frame",
             props={"label": "Statement"}, bind={"rows": rows})]
    page = dict(schema="dna.page/1", title="Results", input="live",
                root=dict(kind="stack", children=parts))
    body = json.dumps(page, indent=2)
    Path("results.json").write_text(body)
    with ZipFile("bound.xlsx") as src, ZipFile(tag + ".xlsx", "w", ZIP_DEFLATED) as dst:
        for name in src.namelist():
            data = src.read(name)
            if name == "customXml/item1.xml":
                decl = '<decls><decl id="00000000-0000-0000-0000-000041505001" view="app" schema="1">'
                data = data.replace(b"</dnaViews>", (decl + body + "</decl></decls></dnaViews>").encode())
            dst.writestr(name, data)
    subprocess.run(["dnacalc", "skin", "validate", "results.json", "--workbook", tag + ".xlsx"], check=True)
