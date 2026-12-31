import dnacalc

with dnacalc.Engine() as engine:
    north = engine.new_workbook()
    south = engine.new_workbook()
    north["B2:B3"] = [100, 200]
    south["B2:B3"] = [400, 500]
    a = north.application
    b = south.application
    x = a.get("Range", "B2:B3")
    y = b.get("Range", "B2:B3")
    print(x.Value2, y.Value2)
    report = engine.new_workbook()
    report["A1:D1"] = [["Via", "North + South", "South + North", "Values"]]
    for row, label, app in [(2, "North", a), (3, "South", b)]:
        functions = app.WorksheetFunction
        totals = [functions.call("Sum", x, y), functions.call("Sum", y, x),
                  functions.call("Sum", x.Value2, y.Value2)]
        print(label, totals)
        report[f"A{row}:D{row}"] = [[label, *totals]]
    print(x.Value2, y.Value2)
    report.save("py-totals.xlsx")
