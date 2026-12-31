from dnacalc import Engine
with Engine() as engine:
    book = engine.new_workbook()
    book["A1:B4"] = [["Base rate", 125], ["Holiday rate", None], ["Hours", 6], ["Pay", None]]
    book["B4"] = "=B2*B3"
    sheet = book.application.ActiveSheet
    sheet.get("Range", "A1:B4").ColumnWidth = 20
    for row in (1,2,4):
        sheet.get("Range", "B"+str(row)).NumberFormat = "0.00"
    book.save("book.xlsx")
