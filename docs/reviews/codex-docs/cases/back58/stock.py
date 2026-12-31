from dnacalc import Engine, ExcelError

for style, name in enumerate(("stop", "warning", "information"), 1):
    with Engine() as engine:
        book = engine.new_workbook()
        book["A1:C4"] = [["Product", "Order", "Stock"],
                         ["Blue", 3, 6], ["Green", 4, 20], ["Red", 5, 15]]
        book["D1"] = "Amount"
        for row in (2, 3, 4):
            book[f"D{row}"] = f"=B{row}*75"
        book["A5"] = "Invoice"
        book["D5"] = "=SUM(D2:D4)"
        app = book.application
        app.get("Range", "A1:D5").ColumnWidth = 15
        rule = app.get("Range", "B2:B4").Validation
        rule.call("Add", 1, style, 8, "=C2")
        rule.ErrorTitle = "Review stock"
        rule.ErrorMessage = "Confirm backorder before invoicing."
        rule.ShowError = True
        book.calculate(True)
        book.save(name + ".xlsx")
    with Engine() as engine:
        book = engine.open_workbook(name + ".xlsx")
        try:
            book.enter("B2", "10")
        except ExcelError as exc:
            print(name, exc)
        check = book.application.get("Range", "B2").Validation
        print(name, check.ShowError, check.ErrorMessage, check.Value, book["B2"], book["D5"])
        book.save("python-" + name + ".xlsx")
