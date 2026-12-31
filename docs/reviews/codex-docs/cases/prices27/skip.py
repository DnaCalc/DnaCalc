"""Optional comparison with the Python library and the same prices.xlsx."""
from dnacalc import Engine

for name, operation, skip in [("keep", -4142, True), ("scale", 4, True), ("all", 4, False)]:
    with Engine() as engine:
        book = engine.open_workbook("prices.xlsx")
        app = book.application
        book.calculate(True)
        app.get("Range", "C2:C6").call("Copy")
        app.get("Range", "B2:B6").call("PasteSpecial", -4163, operation, skip, False)
        book.calculate(True)
        print(name, book["B2:B7"], book["D7"])
        book.save(name + ".xlsx")
