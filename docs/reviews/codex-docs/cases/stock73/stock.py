from dnacalc import Engine, Missing

with Engine() as engine:
    book = engine.new_workbook()
    app = book.application
    book["A1:E4"] = [
        ["Item", "Ordered", "In stock", "Dispatch", "Left"],
        ["Tea", 10, 6, None, None],
        ["Milk", 4, 10, None, None],
        ["Bread", 5, 5, None, None],
    ]
    for i in range(2, 5):
        book[f"D{i}"] = f"=B{i}"
        book[f"E{i}"] = f"=C{i}-B{i}"
    app.get("Range", "A1:E4").ColumnWidth = 15
    app.get("Range", "A1:E1").Font.Bold = True
    app.get("Range", "D2:D4").NumberFormat = '"SHIP "0'
    for column, test, label in [
        ("B", "=B2>=5", '"Large "0'),
        ("C", "=C2<7", '"Low "0'),
        ("D", "=D2>C2", '"WAIT"'),
    ]:
        cells = app.get("Range", f"{column}2:{column}4")
        rule = cells.FormatConditions.call("Add", 2, Missing, test)
        rule.NumberFormat = label
        rule.Interior.Color = 255 if column == "D" else 65535
    book.calculate(True)
    book.save("order.xlsx")

for method in ("kept", "again", "reverse", "inspect"):
    with Engine() as engine:
        book = engine.open_workbook("order.xlsx")
        app = book.application

        def rule_at(address):
            return app.get("Range", address).FormatConditions.get("Item", 1)

        large = rule_at("B2:B4")
        low = rule_at("C2:C4")
        print(method, large.Formula1, low.Formula1)
        if method == "reverse":
            low.call("Delete")
            large.call("Delete")
        else:
            large.call("Delete")
            if method == "again":
                low = rule_at("C2:C4")
            if method == "inspect":
                print("After removing Large", low.AppliesTo.Address, low.Formula1)
            low.call("Delete")
        book.calculate(True)
        print(app.get("Range", "D2").DisplayFormat.NumberFormat, book["E2"])
        book.save("py-" + method + ".xlsx")
