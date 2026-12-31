from dnacalc import Engine
for fmt, name in [("000", "order"), ("@", "text"), ("General", "general")]:
    with Engine() as engine:
        book = engine.new_workbook()
        book["A1:F1"] = [["Code", "Quantity", "Unit price", "Charge", "Catalogue", "Price"]]
        book["B2"] = 3
        book["E2:F3"] = [["007", 250], [7, 100]]
        book["C2"] = '=XLOOKUP(A2,E2:E3,F2:F3,"Unknown")'
        book["D2"] = '=IFERROR(B2*C2,"Hold")'
        app = book.application
        app.get("Range", "A1:F3").ColumnWidth = 12
        app.get("Range", "A2").NumberFormat = fmt
        book.calculate(True)
        book.save(name + ".xlsx")
