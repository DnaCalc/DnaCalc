from dnacalc import Engine
for mode in ("down", "row"):
    with Engine() as engine:
        book = engine.open_workbook("pay.xlsx")
        area = book.application.get("Range", "A2:C2")
        if mode == "down":
            area.call("Insert", -4121)
        else:
            area.EntireRow.call("Insert")
        book.calculate(True)
        print(mode, book["A3:C5"])
        book.save("py-" + mode + ".xlsx")
