from dnacalc import Engine
with Engine() as engine:
    book = engine.open_workbook("remaining.xlsx")
    app = book.application
    app.get("Range", "A6:B6").call("Cut", app.get("Range", "A5"))
    book.calculate(True)
    book.save("aligned.xlsx")
