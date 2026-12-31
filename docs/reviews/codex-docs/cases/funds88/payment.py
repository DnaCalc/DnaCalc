from dnacalc import Engine, ExcelError
for name in ["pending","reverse","low","high","blank","error"]:
    with Engine() as engine:
        path = ("pending" if name == "reverse" else name) + ".xlsx"
        book = engine.open_workbook(path)
        src = ["Funds!R1C1:R3C2","Funds!R5C1:R7C2"]
        if name == "reverse":
            src.reverse()
        book.calculate(True)
        print(name, book["Funds!A6"], book.why("Funds!A6"))
        try:
            print(book.application.get("Range","Payment!A1").call("Consolidate",src,-4157,True,True,False))
        except ExcelError as why:
            print("refused", why)
            continue
        book.calculate(True)
        print(book["Payment!A1:B10"])
        book.save("py-" + name + ".xlsx")
