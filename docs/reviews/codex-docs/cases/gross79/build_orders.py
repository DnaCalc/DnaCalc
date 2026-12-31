from dnacalc import Engine, Missing

with Engine() as engine:
    b = engine.new_workbook()
    b["A1:B3"] = [["Price", 100], ["Gross", None], ["Units", 6]]
    b["A4"] = "Total"
    b["B2"] = "=B1*1.15"
    b["B4"] = "=ROUND(B2*B3,2)"
    b["D1:F1"] = [["Price", "Table", "Per row"]]
    b["D3:D5"] = [75, 100, 120]
    b["E2"] = "=B4"
    for row in range(3,6):
        b[f"F{row}"] = f"=ROUND(D{row}*1.15*$B$3,2)"
    r = lambda address: b.application.get("Range", address)
    r("A1:F5").ColumnWidth = 14
    r("D2:E5").call("Table", Missing, r("B1"))
    b.calculate(True)
    print(b["D3:F5"])
    b.save("book.xlsx")
