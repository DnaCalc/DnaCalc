import dnacalc
for route in ("none","book","model"):
    for repeats in ([0] if route == "none" else [1,2,3]):
        engine = dnacalc.Engine(macros=dnacalc.GUARDED)
        book = engine.open_workbook("events-s.xlsm")
        for _ in range(repeats):
            if route == "book":
                book.calculate(True)
            else:
                book.application.call("CalculateFull")
        book["Lines!A5"] = 1
        print(route, repeats, book["Notes!A2"], book["Notes!A3"], book["Notes!A4"])
        engine.close()
