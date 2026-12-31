from dnacalc import Engine

for label, address, field in [("block","B2:B4","Formula2"), ("finish","B3","Formula2"),
                              ("times","B2:B3","Value2"), ("calc","B4","Formula2")]:
    with Engine() as engine:
        book = engine.open_workbook("shift.xlsx")
        target = book.application.get("Range", address)
        original = getattr(target, field)
        print(label, original)
        setattr(target, field, original)
        book.calculate(True)
        print(book["B2:B8"])
        book.save(f"py-{label}.xlsx")
