import dnacalc

with dnacalc.Engine() as engine:
    book = engine.new_workbook()
    book["A1:D1"] = [["Units", "Value2", "Formula", "Formula2"]]
    book["A2:A4"] = [1, 4, 6]
    for column, prop in zip("BCD", ["Value2", "Formula", "Formula2"]):
        target = book.application.get("Range", column+"2:"+column+"4")
        setattr(target, prop, "=$A2*75")
        book[column+"5"] = f"=SUM({column}2:{column}4)"
    print(book["A1:D5"])
    book.save("py-charges.xlsx")

with dnacalc.Engine() as engine:
    book = engine.open_workbook("py-charges.xlsx")
    book.calculate(True)
    print(book["B5:D5"])
    print([book.formula(cell) for cell in ("B4","C4","D4")])
