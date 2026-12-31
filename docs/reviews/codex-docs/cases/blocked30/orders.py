from dnacalc import Engine

def inspect(book):
    book.calculate(True)
    print("Sorted cells", book["B2:B4"])
    for address in ("B2", "C2"):
        for step in book.steps(address):
            print("  " * step.depth + step.text, "=", step.value)

for case, middle in [("empty-text", ""), ("label", "Hold"), ("clear", None)]:
    filename = "py-" + case + ".xlsx"
    print(filename)
    with Engine() as engine:
        book = engine.new_workbook()
        book["A1:C1"] = [["Sales", "Sorted", "Bill"]]
        book["A2:A4"] = [150, 200, 65]
        book["B3"] = middle
        book["B2"] = "=SORT(A2:A4)"
        book["C2"] = "=IFERROR(SUM(B2#),0)"
        book.application.get("Range", "A1:C4").ColumnWidth = 14
        inspect(book)
        book.save(filename)
    with Engine() as engine:
        inspect(engine.open_workbook(filename))
