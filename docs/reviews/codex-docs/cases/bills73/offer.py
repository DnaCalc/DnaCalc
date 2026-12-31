from dnacalc import Engine, Missing

with Engine() as engine:
    book = engine.new_workbook()
    book["A1:E4"] = [
        ["Batch", "Estimate", "Offer", "Approved", "Paid"],
        ["Tea", 150, 200, 350, 100],
        ["Milk", 300, 350, 500, 500],
        ["Bread", 275, 300, 400, 200],
    ]
    app = book.application
    table = app.ActiveSheet.ListObjects.call("Add", 1, app.get("Range", "A1:E4"), Missing, 1)
    table.Name = "Bills"
    book["A6:A8"] = ["Approved", "Paid", "Balance"]
    book["B6"] = "=SUM(Bills[Approved])"
    book["B7"] = "=SUM(Bills[Paid])"
    book["B8"] = "=B6-B7"
    app.get("Range", "A1:E8").ColumnWidth = 15
    app.get("Range", "A8:B8").Font.Bold = True
    book.calculate(True)
    book.save("bills.xlsx")

for method in ("column", "again", "range", "before", "replace"):
    with Engine() as engine:
        book = engine.open_workbook("bills.xlsx")
        table = book.application.ActiveSheet.ListObjects.get("Item", "Bills")
        offer = table.ListColumns.get("Item", "Offer")
        cells = offer.DataBodyRange
        print(method, offer.Name, cells.Address, book["B8"])
        if method == "before":
            cells.call("ClearContents")
        table.ListColumns.get("Item", "Estimate").call("Delete")
        if method == "again":
            offer = table.ListColumns.get("Item", "Offer")
        print(offer.Name, offer.DataBodyRange.Address, cells.Address)
        if method == "replace":
            offer.DataBodyRange.Value2 = [[200], [300], [400]]
        elif method != "before":
            target = cells if method == "range" else offer.DataBodyRange
            target.call("ClearContents")
        book.calculate(True)
        print(book["B6:B8"])
        book.save("py-" + method + ".xlsx")
