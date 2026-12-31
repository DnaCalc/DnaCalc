from dnacalc import Engine, ExcelError

def accepted(book):
    orders = []
    for units in [1, 6, 7, 10, 20, 21]:
        try:
            book.enter("E2", str(units))
            orders.append(units)
        except ExcelError as exc:
            assert "validation restrictions" in str(exc)
    return orders

for action in ["Add", "Modify"]:
    for fallback in [0, 5, 6, 20, 100]:
        for inline in [False, True]:
            path = f"{action}{fallback}-{inline}.xlsx"
            with Engine() as engine:
                book = engine.open_workbook("base.xlsx")
                book["E3"] = f"=IFERROR(XLOOKUP(E1,A2:A4,B2:B4),{fallback})"
                rule = book.application.get("Range","E2").Validation
                if action == "Modify":
                    rule.call("Add", 1, 1, 8, "=E3")
                rule.call(action, 1, 1, 8, book.formula("E3") if inline else "=E3")
                book.calculate(True)
                assert book["E3"] == 6
                book.save(path)
                before = accepted(book)
            with Engine() as engine:
                book = engine.open_workbook(path)
                book.calculate(True)
                assert book["E3"] == 6 and accepted(book) == before
                print(action, inline, fallback, before)
