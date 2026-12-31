from dnacalc import Engine

for name in ["above", "beside", "twice", "headers", "reopen", "empty", "west"]:
    with Engine() as engine:
        book = engine.open_workbook("orders.xlsx")
        cells = lambda key: book.application.get("Range", key)
        def take(test, target):
            book.calculate(True)
            result = cells("A9:C13").call("AdvancedFilter", 2, cells(test), cells(target), False)
            book.calculate(True)
            print(name, result, book["E10:E13"], book["F1:H3"])
        if name in ["twice", "headers", "reopen", "west"]:
            take("D1:D2", "F1")
        if name == "reopen":
            book.save("first.xlsx")
            book.close()
            book = engine.open_workbook("first.xlsx")
        if name == "empty":
            book["D5"] = "South"
        if name != "west":
            take("D4:D5", {"above":"A1", "empty":"A1", "headers":"F1:H1"}.get(name,"F1"))
        book.save("py-" + name + ".xlsx")
