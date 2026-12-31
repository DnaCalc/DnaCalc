from pathlib import Path
from dnacalc import Engine
from zipfile import ZipFile, ZIP_DEFLATED
import html
import json
import subprocess

def skin(*args):
    return json.loads(subprocess.check_output(["dnacalc", "skin", *args, "--json"]))

with Engine() as engine:
    b = engine.new_workbook()
    b["A1:D1"] = [["Sales", "Sorted", "Orders", "Bill"]]
    b["A2:A7"] = [150, 200, 65, 120, 75, 35]
    b["C2"] = 2
    b["B2"] = "=SORT(FILTER(A2:A7,SEQUENCE(6)<=C2))"
    b["D2"] = "=IFERROR(SUM(B2#),0)"
    b.application.get("Range", "A1:D7").ColumnWidth = 14
    b.calculate(True)
    print(b["B2:D3"])
    b.save("sales.xlsx")

for name, address in [("extra","B5"), ("start","B2"), ("source","A5")]:
    fields = ["Sheet1!"+a for a in ["C2", address, "D2", "B1:B7"]]
    skin("bind", "sales.xlsx", *fields, "--out", "bound.xlsx")
    anchors = skin("anchors", "bound.xlsx")["anchors"]
    assert [a["address"] for a in anchors] == fields
    parts = []
    for anchor, component, label in zip(anchors, ["input","input","value","data-frame"],
                                        ["Orders","Amount","Bill","Sorted"]):
        key = "rows" if component == "data-frame" else "value"
        parts.append(dict(kind="part", id=label.lower(), component=component,
                          props=dict(label=label), bind={key:anchor}))
    page = dict(schema="dna.page/1", title="Sales", input="live",
                root=dict(kind="stack", children=parts))
    body = json.dumps(page, indent=2)
    Path(name+".json").write_text(body)
    decl = ('<decls><decl id="00000000-0000-0000-0000-000041505001" view="app" schema="1">'
            + html.escape(body, quote=False) + '</decl></decls>')
    with ZipFile("bound.xlsx") as zin, ZipFile(name+".xlsx","w",ZIP_DEFLATED) as zout:
        for path in zin.namelist():
            data = zin.read(path)
            if path == "customXml/item1.xml":
                data = data.replace(b"</dnaViews>", decl.encode()+b"</dnaViews>")
            zout.writestr(path, data)
    print(name, skin("validate",name+".json","--workbook",name+".xlsx")["bindings_checked"])
