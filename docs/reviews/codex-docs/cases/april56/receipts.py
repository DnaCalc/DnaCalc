from dnacalc import Engine, Missing

for name in ("receipts", "table"):
    with Engine(locale="en-GB") as engine:
        book = engine.new_workbook()
        book["A1:C1"] = [["Date", "Paid", "Receipt"]]
        for row, day in enumerate(("31/03/2028", "01/04/2028", "02/04/2028", "03/04/2028"), 2):
            book.enter(f"A{row}", day)
        book["B2:B5"] = [125, 250, 250, 100]
        book["C2:C5"] = ["R14", "R15", "R16", "R17"]
        book["A6:A8"] = ["Visible", "March", "April"]
        book["B6"] = "=SUBTOTAL(109,B2:B5)"
        book["B7"] = '=SUMIF(A2:A5,"<"&DATE(2028,4,1),B2:B5)'
        book["B8"] = '=SUMIF(A2:A5,">="&DATE(2028,4,1),B2:B5)'
        app = book.application
        app.get("Range","A1:C1").ColumnWidth = 16
        area = app.get("Range","A1:C5")
        if name == "table":
            app.ActiveSheet.ListObjects.call("Add", 1, area, Missing, 1)
        area.call("AutoFilter", 1, ">=46844")
        book.calculate(True)
        assert book["B6:B8"] == [[600], [125], [600]]
        book.save(name + ".xlsx")
