from dnacalc import Engine

with Engine() as engine:
    book = engine.new_workbook()
    cells = lambda address: book.application.get("Range", address)
    book["A1:D1"] = [["Bank record", "Ref", "Paid on", "Payment"]]
    book["A2:A4"] = ["0012|31/12/2026|750.00", "12|12/10/2026|200.00", "10E2|01/01/2027|350.00"]
    for col, width in zip("ABCD", [29, 10, 16, 14]):
        cells(col + "1").ColumnWidth = width
    cells("A1:D1").Font.Bold = True
    cells("C2:C4").NumberFormat = "yyyy-mm-dd"
    book["A6:A8"] = ["All receipts", "Paid by year end", "Still due on 950"]
    book["D6"] = "=SUM(D2:D4)"
    book["D7"] = '=SUMIF(C2:C4,"<"&DATE(2027,1,1),D2:D4)'
    book["D8"] = "=950-D7"
    cells("A8:D8").Font.Bold = True
    book.calculate(True)
    book.save("bank.xlsx")

for name, separators in [("explicit", [".", ","]), ("default", [])]:
    with Engine() as engine:
        book = engine.open_workbook("bank.xlsx")
        cells = lambda address: book.application.get("Range", address)
        book.calculate(True)
        print(name, cells("A2:A4").call(
            "TextToColumns", cells("B2"), 1, 1, False, False, False, False, False,
            True, "|", [[1, 2], [2, 4], [3, 1]], *separators))
        book.calculate(True)
        print(cells("B2:D4").Value2, cells("C2").Text, book["D6:D8"])
        book.save("py-" + name + ".xlsx")
