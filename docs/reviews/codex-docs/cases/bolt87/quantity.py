from dnacalc import Engine

for name in ["record", "scale", "clean"]:
    with Engine() as engine:
        book = engine.new_workbook()
        cells = lambda key: book.application.get("Range", key)
        book["A1:B4"] = [["Item", "Qty"], ["a", 5], ["b", 15], ["c", 25]]
        book["D1:D2"] = ["Qty", ">20"]
        if name == "record":
            book["G2:G6"] = ["old"] * 5
            book["G8"] = "isolated"
            book["H2"] = "near"
            cells("G1:H8").NumberFormat = "0.000"
        else:
            book["A4:B4"] = [["Bolts", 25000]]
            book["A2:A3"] = ["Clips", "Hooks"]
            cells("A1:H1").ColumnWidth = 10
            cells("A1:B1").Font.Bold = True
            if name == "scale":
                cells("H2:H8").NumberFormat = "0,"
            book["D4"] = "Check"
            book["D5"] = '=IF(H2=B4,"MATCH","REVIEW")'
        book.calculate(True)
        book.save(name + ".xlsx")
        cells("A1:B4").call("AdvancedFilter", 2, cells("D1:D2"), cells("G1"), False)
        book.calculate(True)
        print(name, book["H2"], cells("H2").NumberFormat, cells("H2").Text, book["D5"])
        book.save("py-" + name + ".xlsx")
