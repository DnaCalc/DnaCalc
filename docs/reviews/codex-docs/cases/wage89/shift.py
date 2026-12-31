from dnacalc import Engine

with Engine() as engine:
    book = engine.new_workbook()
    book["A1:A8"] = ["Shift", "Start", "Finish", "Duration", "At least 8h?",
                     "Full hours", "Hourly rate", "Pay"]
    book["B1"] = "Recorded"
    book.enter("B2", "08:00")
    book.enter("B3", "16:00")
    book["B4"] = "=B3-B2"
    book["B5"] = "=B4>=TIME(8,0,0)"
    book["B6"] = "=INT(B4*24)"
    book["B7"] = 150
    book["B8"] = "=B6*B7"
    cells = lambda address: book.application.get("Range", address)
    cells("A1:B1").ColumnWidth = 18
    cells("A1:B1").Font.Bold = True
    cells("B2:B3").NumberFormat = "hh:mm"
    cells("B4").NumberFormat = "[h]:mm"
    cells("B7:B8").NumberFormat = "#,##0.00"
    cells("A8:B8").Font.Bold = True
    print(book["B2:B8"])
    book.save("shift.xlsx")
