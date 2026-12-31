from dnacalc import Engine, Missing

for field, test, tag in [(3, "<>Hold", "exclude"), (3, "Send", "include"), (1, "<=4", "quantity")]:
    with Engine() as engine:
        book = engine.new_workbook()
        book["A1:C4"] = [["Units", "Amount", "Dispatch"],
                         [2, None, None], [9, None, None], [4, None, None]]
        app = book.application
        app.get("Range", "A1:C9").ColumnWidth = 15
        rows = app.get("Range", "A1:C4")
        table = app.ActiveSheet.ListObjects.call("Add", 1, rows, Missing, 1)
        table.Name = "Orders"
        book.enter("B2", "=[@Units]*75")
        book.enter("C2", '=IF([@Units]>4,"Hold","Send")')
        book["A8:A9"] = ["Ship now", "Check"]
        book["B8"] = "=SUBTOTAL(109,Orders[Amount])"
        book["B9"] = '=SUMIF(Orders[Dispatch],"Send",Orders[Amount])'
        app.ActiveSheet.PageSetup.PrintArea = "A1:B8"
        book.calculate(True)
        rows.call("AutoFilter", field, test)
        book.calculate(True)
        assert book["B8"] == book["B9"] == 450
        book.save(tag + ".xlsx")

    for units in ("6", "3"):
        with Engine() as engine:
            book = engine.open_workbook(tag + ".xlsx")
            book.enter("A5", units)
            book.calculate(True)
            output = f"py-{tag}-{units}.xlsx"
            print(output, book["C5"], book["B8:B9"])
            book.save(output)
            book.application.get("Range", "A1:C5").call("AutoFilter", field, test)
            book.calculate(True)
            print("Reapplied", book["B8:B9"])
            book.save("again-" + output)
