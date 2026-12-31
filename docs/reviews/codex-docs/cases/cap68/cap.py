from dnacalc import Engine, ExcelError

lookup = "=IFERROR(XLOOKUP(E1,A2:A4,B2:B4),20)"
with Engine() as engine:
    book = engine.new_workbook()
    book["A1:B4"] = [["Product", "Limit"], ["Milk", 10], ["Bread", 12], ["Tea", 6]]
    book["D1:E7"] = [["Order", "Tea"], ["Units", 3], ["Limit", None], ["Allowed", None],
                     ["Excess", None], ["Price", 75], ["Invoice", None]]
    preview = engine.formula(lookup)
    preview["A2:B4"] = book["A2:B4"]
    preview["E1"] = "Tea"
    print("Preview", preview.problems, preview.value)
    book["E3"] = lookup
    book["E4"] = "=E2<=E3"
    book["E5"] = "=MAX(E2-E3,0)"
    book["E7"] = "=E2*E6"
    app = book.application
    app.get("Range", "A1:E7").ColumnWidth = 13
    app.get("Range", "C1").ColumnWidth = 4
    app.get("Range", "D7:E7").Font.Bold = True
    book.save("base.xlsx")

for name in ["copy", "cell", "prefix", "older", "custom", "missing"]:
    with Engine() as engine:
        b = engine.open_workbook("base.xlsx")
        text = b.formula("E3")
        assert text == lookup
        if name == "cell":
            text = "=E3"
        if name == "prefix":
            text = text.replace("XLOOKUP", "_xlfn.XLOOKUP")
        if name == "older":
            text = "=IFERROR(VLOOKUP(E1,A2:B4,2,FALSE),20)"
        if name == "missing":
            text = "=XLOOKUP(E1,A2:A4,B2:B4,20)"
        rule = b.application.get("Range","E2").Validation
        if name == "custom":
            rule.call("Add", 7, 1, 1, "=E2<=" + text[1:])
        else:
            rule.call("Add", 1, 1, 8, text)
        rule.ErrorTitle = "Order"
        rule.ErrorMessage = "Over limit"
        rule.ShowError = True
        b.calculate(True)
        print(name, rule.Formula1, b["E3"])
        for count in [6, 10, 20, 21]:
            try:
                b.enter("E2", str(count))
                print("Accepted", count, rule.Value, b["E4"], b["E7"])
            except ExcelError as why:
                print("Stopped", count, why)
            b["E2"] = 3
        b.save(name + ".xlsx")
