from dnacalc import Engine

with Engine() as engine:
    b = engine.new_workbook()
    app = b.application
    b["A1:D1"] = [["Customer", "Amount", "Due", "Credit ends"]]
    b["A2:C2"] = [["North", 1200, 46380]]
    b["D2"] = "=C2+30"
    app.get("Range", "A1:D2").ColumnWidth = 18
    app.get("Range", "C2:D2").NumberFormat = "yyyy-mm-dd"
    b.save("old.xlsx")
    app.ActiveWorkbook.Date1904 = True
    b.save("book.xlsx")
