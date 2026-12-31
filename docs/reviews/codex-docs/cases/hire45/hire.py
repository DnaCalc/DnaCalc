"""Create a one-day hire and bind its start, end and charge for a terminal App."""
import json
import subprocess
from pathlib import Path
from zipfile import ZipFile, ZIP_DEFLATED
from dnacalc import Engine

def cli(*args):
    return json.loads(subprocess.check_output(["dnacalc", *args, "--json"]))

with Engine(locale="en-US") as engine:
    book = engine.new_workbook()
    book["A1:A6"] = ["Hire", "Out", "Back", "Days", "Daily price", "Due"]
    book["B1"] = "Booking"
    book.enter("B2", "12/24/2026 08:00")
    book.enter("B3", "12/25/2026 08:00")
    book["B4"] = "=B3-B2"
    book["B5"] = 375
    book["B6"] = "=CEILING(B4,1)*B5"
    area = book.application.get
    area("Range", "A1:B6").ColumnWidth = 25
    area("Range", "B2:B3").NumberFormat = "yyyy-mm-dd hh:mm:ss"
    area("Range", "B4").NumberFormat = "0.00"
    book.save("form.xlsx")

parts = [("input", "Out", "B2"), ("value", "Back", "B3"),
         ("value", "Days", "B4"), ("value", "Due", "B6")]
anchors = cli("skin", "bind", "form.xlsx", *["Sheet1!" + c for _, _, c in parts],
              "--out", "bound.xlsx")["anchors"]
children = []
for kind, label, cell in parts:
    pair = next(a for a in anchors if a["address"] == "Sheet1!" + cell)
    children.append(dict(kind="part", id=label.lower(), component=kind,
                         props={"label": label}, bind={"value": pair}))
for name, mode in [("hire", "live"), ("batch", "batched")]:
    page = dict(schema="dna.page/1", title="Equipment hire", input=mode,
                root=dict(kind="stack", children=children))
    body = json.dumps(page, indent=2)
    Path(name + ".json").write_text(body)
    with ZipFile("bound.xlsx") as src, ZipFile(name + ".xlsx", "w", ZIP_DEFLATED) as dest:
        for key in src.namelist():
            data = src.read(key)
            if key == "customXml/item1.xml":
                start = '<decls><decl id="00000000-0000-0000-0000-000041505001" view="app" schema="1">'
                data = data.replace(b"</dnaViews>", (start + body + "</decl></decls></dnaViews>").encode())
            dest.writestr(key, data)
    assert cli("skin", "validate", name + ".json", "--workbook", name + ".xlsx")["bindings_checked"] == 4
