from dnacalc import Engine

for name in ["New", "Fixed", "Different", "Plain"]:
    with Engine() as engine:
        book = engine.open_workbook(name + ".xlsx")
        book.calculate(True)
        book.application.get("Range","A1:D5").call("Subtotal",1,-4157,[2,3],True,False,1)
        book.calculate(True)
        print(name,book["A1:D8"])
        book.save("py-" + name + ".xlsx")
        book.application.ActiveSheet.Outline.call("ShowLevels",2)
        book.calculate(True)
        book.save("short-" + name + ".xlsx")
