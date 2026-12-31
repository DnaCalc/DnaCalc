"""Check the maximum again after the supplier adds a restriction for tea."""
from dnacalc import Engine, ExcelError, Missing

for method in ("product", "limit", "add"):
    for mode in ("text", "cell"):
        with Engine() as engine:
            book = engine.open_workbook("base.xlsx")
            book["A4:B4"] = [[None, None]]
            app = book.application
            rows = app.get("Range", "A1:B3")
            table = app.ActiveSheet.ListObjects.call("Add", 1, rows, Missing, 1)
            table.Name = "Caps"
            book["E3"] = "=IFERROR(XLOOKUP(E1,Caps[Product],Caps[Limit]),20)"
            rule = app.get("Range","E2").Validation
            rule.call("Add",1,1,8,book.formula("E3") if mode == "text" else "=E3")
            rule.ShowError = True
            assert book["E3"] == 20
            if method == "add":
                table.ListRows.call("Add")
            if method == "limit":
                book["B4"] = "=12/2"
                book["A4"] = "Tea"
            else:
                book["A4"] = "Tea"
                book["B4"] = "=12/2"
            book.calculate(True)
            try:
                book.enter("E2","10")
            except ExcelError as why:
                assert "validation restrictions" in str(why)
            file = f"order-{method}-{mode}.xlsx"
            print(file, table.ListRows.Count, book["E3"], book["E2"], book["E7"])
            book.save(file)
        with Engine() as engine:
            book = engine.open_workbook(file)
            book.calculate(True)
            print("again",book["E3"],book["E2"],book["E7"])
