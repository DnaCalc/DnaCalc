from dnacalc import Engine
for name in ("missing", "division", "priced"):
    with Engine() as engine:
        book = engine.open_workbook(name+".xlsx")
        book.calculate(True)
        app = book.application
        print(name, book["A3"], app.get("Range","A3").Value2)
        app.get("Range","B2:B4").Value2 = app.get("Range","A2:A4").Value2
        for i in range(2,5):
            app.get("Range",f"D{i}").Value2 = app.get("Range",f"A{i}").Value2
        book.calculate(True)
        print(book["A5:D5"])
        book.save("py-"+name+".xlsx")
