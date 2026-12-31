"""Promote a new loan offer, then remove only the previous terms."""
from dnacalc import Engine

with Engine() as engine:
    book = engine.new_workbook()
    book["A1:B3"] = [["Amount", 250_000], ["Months", 240], ["Rate", 0.0925]]
    book["A4"] = "Payment"
    book["B4"] = "=PMT(B3/12, B2, -B1)"
    print(round(book["B4"], 2), book.formula("B4"))
    sheet = book.application.ActiveSheet
    sheet.get("Range", "A1:B4").ColumnWidth = 16
    sheet.get("Range", "B3").NumberFormat = "0.00%"
    sheet.get("Range", "B4").NumberFormat = "#,##0.00"
    inputs = sheet.get("Range", "B1:B3")
    sheet.Scenarios.call("Add", "Draft", inputs)
    book["B3"] = 0.115
    print(round(book["B4"], 2))
    sheet.Scenarios.call("Add", "Approved", inputs)
    book.save("offers.xlsx")

for route in ("held", "index", "refresh", "inspect"):
    with Engine() as engine:
        book = engine.open_workbook("offers.xlsx")
        sheet = book.application.ActiveSheet
        old = sheet.get("Scenarios", 2 if route == "index" else "Approved")
        draft = sheet.get("Scenarios", "Draft")
        print(route, old.Name, old.Values, draft.Name, draft.Values)
        old.Name = "Previous"
        if route == "inspect":
            try:
                print("After rename", old.Name)
            except Exception as why:
                print(why)
        draft.Name = "Approved"
        if route == "refresh":
            old = sheet.get("Scenarios", "Previous")
        if route == "inspect":
            print("After promotion", old.Name, old.Values)
        print("Delete", old.call("Delete"))
        book.save(route + "-py.xlsx")
    with Engine() as engine:
        book = engine.open_workbook(route + "-py.xlsx")
        sheet = book.application.ActiveSheet
        assert sheet.Scenarios.Count == 1
        left = sheet.get("Scenarios", 1)
        left.call("Show")
        book.calculate(True)
        print("Left", left.Name, book["B3"], round(book["B4"], 2))
        book.save(route + "-py-shown.xlsx")
