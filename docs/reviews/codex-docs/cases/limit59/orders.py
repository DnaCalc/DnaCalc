from dnacalc import Engine, ExcelError, Missing

for shape in ("grow", "ready", "range"):
    for kind in ("custom", "whole"):
        name = shape + "-" + kind
        with Engine() as engine:
            book = engine.new_workbook()
            book["A1:B4"] = [["Units", "Amount"], [2, None], [1, None], [2, None]]
            app = book.application
            app.get("Range", "A1:E12").ColumnWidth = 13
            rows = app.get("Range", "A1:B5" if shape == "ready" else "A1:B4")
            table = app.ActiveSheet.ListObjects.call("Add", 1, rows, Missing, 1)
            table.Name = "Orders"
            book.enter("B2", "=[@Units]*75")
            book["D7:D10"] = ["Stock", "Sold", "Left", "Invoice"]
            book["E7"] = 10
            book["E8"] = "=SUM($A$2:$A$12)" if shape == "range" else "=SUM(Orders[Units])"
            book["E9"] = "=E7-E8"
            book["E10"] = "=SUM(Orders[Amount])"
            rule = app.get("Range", "A2:A12").Validation
            if kind == "custom":
                rule.call("Add", 7, 1, 1, "=$E$9>=0")
            else:
                rule.call("Add", 1, 1, 8, "=$E$9+A2")
            rule.ErrorTitle = "Stock"
            rule.ErrorMessage = "Too many units"
            rule.ShowError = True
            book.calculate(True)
            assert book["E9"] == 5 and book["E10"] == 375
            book.save(name + ".xlsx")
        for count in ("5", "6"):
            with Engine() as engine:
                book = engine.open_workbook(name + ".xlsx")
                check = book.application.get("Range", "A5").Validation
                print(name, count, "before", check.Formula1, check.ShowError, check.Value)
                try:
                    book.enter("A5", count)
                except ExcelError as error:
                    print("Refused", error)
                book.calculate(True)
                check = book.application.get("Range", "A5").Validation
                print("after", check.Formula1, check.Value, book["E7:E10"])
                book.save(f"py-{name}-{count}.xlsx")
