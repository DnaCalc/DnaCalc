"""Create a payment list, then paste the same list through the Excel object model."""
from dnacalc import Engine, Missing

with Engine() as engine:
    book = engine.new_workbook()
    book["A1:D4"] = [
        ["Batch", "Pay", "Limit", "Allowed"],
        ["Blue", 500, 600, None],
        ["Gold", 350, 300, None],
        ["Silver", 700, 750, None],
    ]
    for row in range(2, 5):
        book[f"D{row}"] = f"=B{row}<=C{row}"
    sheet = book.application.ActiveSheet
    sheet.get("Range", "A1:E12").ColumnWidth = 15
    amounts = sheet.get("Range", "B2:B4")
    warning = amounts.FormatConditions.call("Add", 2, Missing, "=B2>C2")
    warning.Interior.Color = 255
    warning.NumberFormat = '"HOLD"'
    book.calculate(True)
    book.save("pay.xlsx")

for layout in ("down", "across"):
    with Engine() as engine:
        book = engine.open_workbook("pay.xlsx")
        sheet = book.application.ActiveSheet
        sheet.get("Range", "A1:D4").call("Copy")
        across = layout == "across"
        sheet.get("Range", "A7").call("PasteSpecial", -4104, Missing, False, across)
        book.calculate(True)
        for cell in (("B8", "C8", "D8") if across else ("B8", "B9", "B10")):
            red = sheet.get("Range", cell).DisplayFormat.Interior.Color == 255
            print(layout, cell, book[cell], "HOLD" if red else "pay")
        book.save("py-" + layout + ".xlsx")
