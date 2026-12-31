from dnacalc import Engine

with Engine() as engine:
    book = engine.new_workbook()
    book["A1:D4"] = [
        ["Job", "Hours", "Rate", "Wages"],
        ["Packing", 6, 75, None],
        ["Loading", 4, 90, None],
        ["Sorting", 7, 80, None],
    ]
    book["A5"] = "Total"
    book["A7:B7"] = [["Last week", 1550]]
    app = book.application
    names = app.ActiveWorkbook.Names
    names.call("Add", "LastWeek", "=Sheet1!$B$7")
    names.call("Add", "HoursWorked", "=Sheet1!$B$2:$B$4")
    names.call("Add", "PayRate", "=Sheet1!$C$2:$C$4")
    for row in range(2, 5):
        book[f"D{row}"] = f"=B{row}*C{row}"
    book["D5"] = "=SUM(D2:D4)"
    book["C7"] = "Check"
    book["D7"] = "=SUMPRODUCT(HoursWorked,PayRate)"
    app.get("Range", "A1:D7").ColumnWidth = 15
    app.get("Range", "A5:D5").Font.Bold = True
    book.calculate(True)
    book.save("jobs.xlsx")

for method in ("held", "again", "range", "noinsert", "keep"):
    with Engine() as engine:
        book = engine.open_workbook("jobs.xlsx")
        app = book.application
        names = app.ActiveWorkbook.Names
        hours = names.get("Item", "HoursWorked")
        cells = hours.RefersToRange
        if method != "keep":
            names.get("Item", "LastWeek").call("Delete")
        print(method, hours.Name, hours.RefersTo, cells.Address)
        if method != "noinsert":
            app.get("Range", "A1").EntireRow.call("Insert")
            book["A1"] = "Friday"
        if method == "again":
            hours = names.get("Item", "HoursWorked")
        target = cells if method == "range" else hours.RefersToRange
        print(hours.Name, hours.RefersTo, cells.Address, target.Address)
        target.Value2 = 8
        book.calculate(True)
        print(book["A1:D8"])
        book.save("py-" + method + ".xlsx")
