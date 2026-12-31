"""Make one packing list and bind the same rows as one or two App tables."""
from pathlib import Path
from zipfile import ZipFile, ZIP_DEFLATED
import json
import subprocess
from dnacalc import Engine

with Engine() as engine:
    book = engine.new_workbook()
    book["A1:C1"] = [["Order", "Units", "Dispatch"]]
    book["A2:C201"] = [[n, 10, "Send"] for n in range(1, 200)] + [[200, 40, "HOLD"]]
    book.application.get("Range", "A1:C201").ColumnWidth = 16
    book.application.ActiveSheet.PageSetup.PrintTitleRows = "$1:$1"
    book.save("orders.xlsx")

for tag, refs in [("single", ["A1:C201"]), ("split", ["A1:C101", "A102:C201"]),
                  ("body", ["A2:C201"])]:
    names = ["Sheet1!" + a for a in refs]
    response = subprocess.check_output(["dnacalc", "skin", "bind", "orders.xlsx", *names,
                                        "--out", "bound.xlsx", "--json"])
    parts = []
    for i, binding in enumerate(json.loads(response)["anchors"]):
        parts.append({"kind": "part", "id": "orders" + str(i), "component": "data-frame",
                      "props": {"label": "Packing list " + str(i+1)}, "bind": {"rows": binding}})
    page = {"schema": "dna.page/1", "title": "Dispatch", "input": "live",
            "root": {"kind": "stack", "children": parts}}
    body = json.dumps(page, indent=2)
    Path(tag + ".json").write_text(body)
    with ZipFile("bound.xlsx") as source, ZipFile(tag + ".xlsx", "w", ZIP_DEFLATED) as dest:
        for name in source.namelist():
            content = source.read(name)
            if name == "customXml/item1.xml":
                decl = '<decls><decl id="00000000-0000-0000-0000-000041505001" view="app" schema="1">'
                content = content.replace(b"</dnaViews>", (decl + body + "</decl></decls></dnaViews>").encode())
            dest.writestr(name, content)
    subprocess.run(["dnacalc", "skin", "validate", tag + ".json", "--workbook", tag + ".xlsx"], check=True)
