from dnacalc import Engine

for name in ["text", "quoted", "general"]:
    with Engine() as engine:
        book = engine.new_workbook()
        cells = lambda address: book.application.get("Range", address)
        book["A1:B1"] = [["Work", "Amount"]]
        book["A2:A5"] = ["Call-out", "Parts if approved", "Labour if approved", "Due now"]
        cells("A1").ColumnWidth = 25
        cells("B1").ColumnWidth = 17
        cells("A1:B1").Font.Bold = True
        cells("A5:B5").Font.Bold = True
        book["B2"] = 75
        if name != "general":
            cells("B3:B4").NumberFormat = "@"
        if name == "quoted":
            book.enter("B3", "'=5*125")
            book.enter("B4", "'=3*125")
        else:
            book["B3:B4"] = ["=5*125", "=3*125"]
        book["B5"] = "=SUM(B2:B4)"
        book.calculate(True)
        book.save(name + ".xlsx")

    for action in ["replace", "list", "same"]:
        with Engine() as engine:
            book = engine.open_workbook(name + ".xlsx")
            book.calculate(True)
            cells = lambda address: book.application.get("Range", address)
            print(name, action, book["B2:B5"], cells("B3").PrefixCharacter)
            if action == "list":
                book["B3:B4"] = ["=5*150", "=3*150"]
            else:
                price = "150" if action == "replace" else "125"
                print(cells("B3:B4").call("Replace", "125", price, 2, 1, False))
            book.calculate(True)
            print(book["B2:B5"], cells("B3").NumberFormat, cells("B3").HasFormula)
            book.save("py-" + action + "-" + name + ".xlsx")
