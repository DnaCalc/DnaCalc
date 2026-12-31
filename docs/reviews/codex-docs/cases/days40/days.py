from dnacalc import Engine
for name in ("missing", "waived", "received"):
    with Engine() as engine:
        b = engine.open_workbook(name + ".xlsx")
        app = b.application
        days = app.get("Range", "B2:B4")
        values = days.Value2
        fn = app.WorksheetFunction
        print(name, values, fn.call("Average", days), fn.call("Average", values), engine.AVERAGE(values))
        app.get("Range", "C2:C4").Value2 = values
        b["D2:D4"] = values
        for i in range(2, 5):
            app.get("Range", "E"+str(i)).Value2 = app.get("Range", "B"+str(i)).Value2
        b.calculate(True)
        print(b["A2:E7"])
        b.save("py-"+name+".xlsx")
