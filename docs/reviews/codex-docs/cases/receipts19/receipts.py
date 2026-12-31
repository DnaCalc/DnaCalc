from dnacalc import Engine

receipts = ["24 Dec 2026", 200, 125]
with Engine() as e:
    b = e.new_workbook()
    b["A1:G1"] = [["Cash or date", "One", "Two", "Three", "Direct", "Sheet", "Wrapped"]]
    b["A2:A4"] = receipts
    b.application.get("Range", "A1:G4").ColumnWidth = 14
    for row, col in enumerate("BCD", 2):
        include = [int(i <= row) for i in range(2, 5)]
        selected = e.FILTER(receipts, include)
        direct = e.SUM(selected)
        kept = e.SUM(selected if isinstance(selected, list) else [selected])
        b[f"{col}2:{col}4"] = include
        b[f"E{row}"] = direct
        b[f"F{row}"] = f"=SUM(FILTER(A2:A4,{col}2:{col}4))"
        b[f"G{row}"] = kept
        preview = e.formula("=SUM(FILTER(A2:A4,B2:B4))")
        preview["A2:A4"] = receipts
        preview["B2:B4"] = include
        print(repr(selected), direct, preview.value, b[f"F{row}"], kept)
    b.save("py-receipts.xlsx")

with Engine() as e:
    print(e.open_workbook("py-receipts.xlsx")["E2:G4"])
