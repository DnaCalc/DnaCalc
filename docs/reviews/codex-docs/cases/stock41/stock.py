"""Six stock order templates. The first pair differ only in B2's Stop rule."""
from dnacalc import Engine

for name, limit in [("old", "=C2"), ("book", "=C3"), ("removed", None),
                    ("more", "=C2"), ("fixed", "=6"), ("larger", "=60")]:
    with Engine() as engine:
        book = engine.new_workbook()
        book["A1:E1"] = [["Item", "Ordered", "Available", "Left", "Charge"]]
        book["A2:C3"] = [["Red", 3, 60 if name == "more" else 6], ["Blue", 12, 20]]
        for row in (2, 3):
            book[f"D{row}"] = f"=C{row}-B{row}"
            book[f"E{row}"] = f"=B{row}*75"
        book["A4"] = "Total"
        book["E4"] = "=SUM(E2:E3)"
        app = book.application
        app.get("Range", "A1:E4").ColumnWidth = 15
        if limit:
            app.get("Range", "B2").Validation.call("Add", 1, 1, 8, limit)
        app.get("Range", "B3").Validation.call("Add", 1, 1, 8, "=C3")
        book.calculate(True)
        book.save(name + ".xlsx")
