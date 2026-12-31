from dnacalc import Engine, Missing

with Engine() as engine:
    book = engine.new_workbook()
    book["A1:B3"] = [["Product", "Price"], ["Milk", 100], ["Bread", 75]]
    book["D1:E8"] = [["Order", "Tea"], ["Units", 10], ["Default", 25],
                    ["Unit price", None], ["Invoice", None], ["Check", None],
                    ["Listed", None], ["Cost", 60]]
    app = book.application
    app.get("Range", "A1:E8").ColumnWidth = 14
    app.get("Range", "C1").ColumnWidth = 3
    app.get("Range", "D5:E5").Font.Bold = True
    table = app.ActiveSheet.ListObjects.call("Add", 1, app.get("Range","A1:B3"), Missing, 1)
    table.Name = "Products"
    book["E4"] = "=XLOOKUP(E1,Products[Product],Products[Price],E3)"
    book["E5"] = "=E2*E4"
    book["E6"] = "=E2*XLOOKUP(E1,A2:A9,B2:B9,E3)"
    book["E7"] = "=ROWS(Products)"
    book.save("order.xlsx")

for mode in ["product", "price", "both", "values", "add", "resize"]:
    with Engine() as engine:
        book = engine.open_workbook("order.xlsx")
        if mode in ("add", "resize"):
            app = book.application
            table = app.ActiveSheet.ListObjects.get("Item", "Products")
            if mode == "add":
                table.ListRows.call("Add")
            else:
                table.call("Resize", app.get("Range","A1:B4"))
        if mode == "price":
            book["B4"] = "=E8+5"
            book["A4"] = "Tea"
        elif mode == "both":
            book.enter("A4", "Tea")
            book.enter("B4", "=E8+5")
        elif mode == "values":
            book["A4:B4"] = [["Tea",65]]
        else:
            book["A4"] = "Tea"
            book["B4"] = "=E8+5"
        print(mode, book["A4:B4"], book["E4:E7"])
        book.calculate(True)
        book.save("py-" + mode + ".xlsx")
