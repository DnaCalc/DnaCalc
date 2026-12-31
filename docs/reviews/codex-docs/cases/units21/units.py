from dnacalc import Engine

with Engine() as engine:
    expr = "=SUM(A1:A3)*B1"
    total = engine.formula(expr)
    total["A1:A3"] = [1, 2, 3]
    total["B1"] = 10
    print("Guide", total.value, total.reads)

    book = engine.new_workbook()
    book["A1:A3"] = [1, 2, 3]
    book["B1"] = 10
    book["B2"] = expr
    for value in ("=3*5", 15):
        total["A3"] = value
        book["A3"] = value
        print(value, total.value, book["B2"], total.problems)
        if value == "=3*5":
            book["B3"] = total.value
            book["C2:C3"] = ["Worksheet", "Preview"]
            book.save("py-units.xlsx")
    print("Saved", engine.open_workbook("py-units.xlsx")["B2:B3"])
