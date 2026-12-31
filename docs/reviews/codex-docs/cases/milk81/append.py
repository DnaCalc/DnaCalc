from dnacalc import Engine, ExcelError

for source in ["orders", "lookup"]:
    for mode in ["direct", "repeat", "property", "add"]:
        with Engine() as e:
            b = e.open_workbook(source + ".xlsx")
            c = b.application.get("Range", "C3")
            table = b.application.ActiveSheet.ListObjects.get("Item", "Orders")
            if mode == "property":
                c.Formula = c.Formula
            if mode in ("repeat", "add"):
                b.enter("C3", b.formula("C3"))
            if mode == "add":
                try:
                    table.ListRows.call("Add")
                except ExcelError as err:
                    print(source, mode, err)
                    continue
            b.enter("A5", "Milk")
            b.enter("B5", "4")
            b.calculate(True)
            print(source, mode, b.formula("C3"), table.Range.Address, b["C5"], b["F7:F8"])
            b.save(source + "-py-" + mode + ".xlsx")
