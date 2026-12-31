import dnacalc

for mode in ("close", "keep", "object"):
    with dnacalc.Engine() as engine:
        setup = engine.new_workbook()
        first = engine.new_workbook()
        if mode != "keep":
            setup.close()
        last = engine.new_workbook()
        for book, label, units in [(first, "Paid", 150), (last, "Draft", 300)]:
            book["A1:B1"] = [[label, units]]
            book["C1"] = "=B1*5"
        app = last.application
        active = app.ActiveWorkbook
        print(mode, first.application.ActiveWorkbook.FullName, active.FullName)
        target = active if mode == "object" else app.Workbooks.get("Item", active.FullName)
        sheet = target.get("Worksheets", 1)
        print("selected", sheet.get("Range", "A1").Value2)
        sheet.get("Range", "B1").Value2 = 350
        first.save(mode + "-Paid.xlsx")
        last.save(mode + "-Draft.xlsx")
    with dnacalc.Engine() as engine:
        for label in ("Paid", "Draft"):
            print(engine.open_workbook(mode + "-" + label + ".xlsx")["A1:C1"])
