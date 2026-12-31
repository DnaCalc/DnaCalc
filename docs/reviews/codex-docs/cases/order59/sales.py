from dnacalc import Engine, Missing

for column, name in [(2, "amount"), (1, "units")]:
    with Engine() as engine:
        book = engine.new_workbook()
        book["A1:B4"] = [["Units", "Amount"], [2, None], [-1, None], [4, None]]
        app = book.application
        app.get("Range", "A1:E9").ColumnWidth = 13
        rows = app.get("Range", "A1:B4")
        table = app.ActiveSheet.ListObjects.call("Add", 1, rows, Missing, 1)
        table.Name = "Orders"
        book.enter("B2", "=[@Units]*75")
        book["D7:D9"] = ["Invoice", "Positive", "Records"]
        book["E7"] = "=SUBTOTAL(109,Orders[Amount])"
        book["E8"] = '=SUMIF(Orders[Amount],">0")'
        book["E9"] = "=ROWS(Orders)"
        book.calculate(True)
        rows.call("AutoFilter", column, ">0")
        book.calculate(True)
        assert book["E7"] == book["E8"] == 450
        book.save(name + ".xlsx")

    for values in [["5"], ["5", "2"], ["5", "-2"]]:
        with Engine() as engine:
            book = engine.open_workbook(name + ".xlsx")
            for row, value in enumerate(values, 5):
                book.enter(f"A{row}", value)
            book.calculate(True)
            tag = "py-" + name + "-" + "_".join(values)
            print(tag, book["E7:E9"])
            book.save(tag + ".xlsx")
            source = book.application.get("Range", f"A1:B{row}")
            source.call("AutoFilter", column, ">0")
            print("Reapply", book["E7:E9"])
            book.save("again-" + tag + ".xlsx")
