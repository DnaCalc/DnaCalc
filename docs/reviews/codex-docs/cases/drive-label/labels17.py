"""Make two small tables of product codes and the three model-drive cases."""
import json
from pathlib import Path
import dnacalc

with dnacalc.Engine() as engine:
    book = engine.new_workbook()
    book["A1:B7"] = [["Code", "Price"], ["10E1", 85], ["10E2", 260],
                     [100, 450], [1000, 900], ["SKU1", 85], ["SKU2", 260]]
    book["D1:G1"] = [["Code", "Price", "Text?", "Quote"]]
    book["E2"] = '=XLOOKUP(D2,A2:A7,B2:B7,"absent")'
    book["F2"] = "=ISTEXT(D2)"
    book["G2"] = '=IF(ISNUMBER(E2),TEXT(E2,"0"),"pending")'
    book.save("prices.xlsx")
    book.application.get("Range", "D2").NumberFormat = "@"
    book.save("text.xlsx")

for name, file, prefix in [("general","prices","10E"), ("text","text","10E"), ("sku","prices","SKU")]:
    case = {"format": "dnacalc-drive/1", "case": "price", "workbook": file + ".xlsx",
            "repeat": 2, "each": [["label", "Sheet1!D2", prefix, 2], ["read", "Sheet1!E2:G2"]],
            "whole": ["Sheet1!D2:G2"]}
    Path(name + ".drive.json").write_text(json.dumps(case, indent=2) + "\n")
