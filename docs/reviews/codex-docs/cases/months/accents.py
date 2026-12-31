from datetime import datetime
import dnacalc

with dnacalc.Engine(locale="fr-FR", now=datetime(2026, 1, 1)) as engine:
    book = engine.new_workbook()
    book.application.get("Range", "A1:C13").ColumnWidth = 22
    book["A1:C1"] = [["Numeric input", "Re-entered", "Same date"]]
    for month in range(1, 13):
        row = month + 1
        book.enter(f"A{row}", f"24/{month}")
        text = book.application.get("Range", f"A{row}").Text
        book.enter(f"B{row}", text)
        book[f"C{row}"] = f"=A{row}=B{row}"
    book.save("dates.xlsx")

with dnacalc.Engine(locale="fr-FR") as engine:
    book = engine.open_workbook("dates.xlsx")
    for row in range(2, 14):
        a = book.application.get("Range", f"A{row}")
        b = book.application.get("Range", f"B{row}")
        print(a.Text, b.Text, b.NumberFormat, book[f"C{row}"])
