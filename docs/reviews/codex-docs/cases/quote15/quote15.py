import dnacalc

for mode in ["first", "heading", "calculate"]:
    with dnacalc.Engine() as engine:
        source = engine.open_workbook("holdings.xlsx")
        if mode == "heading":
            print(source["A1"])
        if mode == "calculate":
            source.calculate(True)
        app = source.application
        print(mode, app.Calculation, app.CalculationState)
        try:
            amount = app.call("Evaluate", "=IF(ISNUMBER(C2),C2+D2,NA())")
            print(amount, app.get("Range", "A2").Value2, app.get("Range", "C2").Text)
            report = engine.new_workbook()
            report["A1:B1"] = [["Including fee", amount]]
            report.save("py-quote.xlsx")
        except dnacalc.ExcelError as error:
            print("refused", error)
        print(source["A2:D2"])
        assert source["C2"] is dnacalc.Unsupported
