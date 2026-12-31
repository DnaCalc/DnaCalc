from dnacalc import Engine, ExcelError

with Engine() as engine:
    book = engine.new_workbook()
    cells = lambda address: book.application.get("Range", address)
    book["A1:C5"] = [["Branch", "Delivery", "Charge"],
                     ["West", "Bread", 300], ["West", "Milk tomorrow", 450],
                     ["North", "Sugar", 150], ["North", "Oil", 600]]
    book["A7"] = "Due today"
    book["C7"] = "=SUBTOTAL(109,C2:C5)"
    book["A9:C9"] = [["Internal", "Cost", 500]]
    cells("A1:C1").ColumnWidth = 18
    cells("A1:C1").Font.Bold = True
    cells("A7:C7").Font.Bold = True
    cells("A3").EntireRow.Hidden = True
    cells("A9").EntireRow.Hidden = True
    book.calculate(True)
    book.save("orders.xlsx")

for name in ["remove", "only", "above", "open", "filter"]:
    with Engine() as engine:
        book = engine.open_workbook("orders.xlsx")
        book.calculate(True)
        cells = lambda address: book.application.get("Range", address)
        print(name, "before", cells("A3").EntireRow.Hidden, book["C7"])
        if name == "filter":
            cells("A3").EntireRow.Hidden = False
            cells("A1:C5").call("AutoFilter", 2, "<>Milk tomorrow")
        if name != "only":
            try:
                cells("A1:C5").call("Subtotal", 1, -4157, [3], True, False, int(name != "above"))
            except ExcelError as exc:
                if name != "filter":
                    raise
                print(exc)
                continue
            book.calculate(True)
            print("grouped", book["C10"])
            if name == "open":
                book.save("grouped.xlsx")
                book.close()
                book = engine.open_workbook("grouped.xlsx")
                book.calculate(True)
        cells("A1:C5" if name == "only" else "A1:C8").call("RemoveSubtotal")
        book.calculate(True)
        print("after", cells("A3").EntireRow.Hidden, book["C7"], cells("A9").EntireRow.Hidden)
        book.save("py-" + name + ".xlsx")

with Engine() as engine:
    book = engine.open_workbook("grouped.xlsx")
    book.calculate(True)
    print("repeat before", book["C10"])
    book.application.get("Range", "A1:C8").call("Subtotal", 1, -4157, [3], True, False, 1)
    book.calculate(True)
    print("repeat after", book["C10"])
    book.save("py-repeat.xlsx")
