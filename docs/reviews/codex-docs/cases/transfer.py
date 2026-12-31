import dnacalc

for method in ("Copy", "Value2"):
    with dnacalc.Engine() as engine:
        sales = engine.new_workbook()
        summary = engine.new_workbook()
        sales["A1:B2"] = [[50, 80], [200, 120]]
        summary["C1:C2"] = [10, 30]
        original = sales.application.get("Range", "B1:B2")
        source = sales.application.get("Range", "A1:A2")
        target = summary.application.get("Range", "C1:C2")
        print(method, "before", original.Value2, source.Value2, target.Value2)
        if method == "Copy":
            source.call("Copy", target)
        else:
            target.Value2 = source.Value2
        sales.save(method + "-sales.xlsx")
        summary.save(method + "-summary.xlsx")
    with dnacalc.Engine() as check:
        print("Sales", check.open_workbook(method + "-sales.xlsx")["A1:B2"])
        print("Summary", check.open_workbook(method + "-summary.xlsx")["C1:C2"])
