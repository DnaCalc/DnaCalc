from dnacalc import Engine

with Engine() as engine:
    book = engine.new_workbook()
    book["A1:C1"] = [["Hours", "Weekly fee", "40 hours?"]]
    book["A4:B4"] = [["Plan", "Fee"]]
    book["B5:B7"] = [600, 800, 1000]
    sheet = book.application.ActiveSheet
    sheet.get("Range", "A1:C7").ColumnWidth = 18
    for cell in ["A2", "A5", "A6", "A7"]:
        sheet.get("Range", cell).NumberFormat = "[h]:mm:ss"
    for cell, hours in zip(["A2", "A5", "A6", "A7"], [40, 32, 40, 48]):
        book.enter(cell, f"{hours}:00")
    book["B2"] = "=XLOOKUP(A2,A5:A7,B5:B7,0)"
    book["C2"] = "=A2=A6"
    print(book["A1:C7"])
    book.save("contract.xlsx")
