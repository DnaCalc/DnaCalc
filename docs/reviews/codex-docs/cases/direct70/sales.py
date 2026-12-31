from dnacalc import Engine

with Engine() as engine:
    book = engine.new_workbook()
    book["A1:B4"] = [["Depot", "Crates"], ["North", 2], ["South", 5], ["West", 1]]
    book["C1:D1"] = [["Goods", "Deposit"]]
    for i in (2, 3, 4):
        book[f"C{i}"] = f"=75*B{i}"
        book[f"D{i}"] = f"=25*B{i}"
    book["C6"] = "Total"
    book["D6"] = "=SUM(C2:D4)"
    app = book.application
    app.get("Range", "A1:D6").ColumnWidth = 13
    book.calculate(True)
    book.save("sales.xlsx")

with Engine() as engine:
    book = engine.open_workbook("sales.xlsx")
    book.calculate(True)
    app = book.application
    for address in ("B2", "B4", "B2:B4"):
        cells = app.get("Range", address).DirectDependents
        print(address, cells.Address, app.WorksheetFunction.call("Sum", cells))
