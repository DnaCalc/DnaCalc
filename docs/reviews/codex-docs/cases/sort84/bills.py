from dnacalc import Engine

with Engine() as engine:
    book = engine.new_workbook()
    book["A1:C4"] = [["Order", "Units", "Due"], ["Milk", 10, 750],
                     ["Tea", 30, 2250], ["Bread", 20, 1500]]
    book["A5"] = "Total"
    book["B5"] = "=SUM(B2:B4)"
    book["C5"] = "=SUM(C2:C4)"
    book.application.get("Range", "A1:C5").ColumnWidth = 17
    book.calculate(True)
    book.save("orders.xlsx")

with Engine() as engine:
    book = engine.open_workbook("orders.xlsx")
    app = book.application
    app.get("Range", "A2:C4").call("Sort", app.get("Range", "B2"), 2)
    book.calculate(True)
    print(book["A2:C5"])
    book.save("python.xlsx")

with Engine() as engine:
    book = engine.open_workbook("orders.xlsx")
    app = book.application
    app.get("Range", "A2:C4").call("Sort", app.get("Range", "B2"))
    book.calculate(True)
    print(book["A2:C5"])
    book.save("python-up.xlsx")
