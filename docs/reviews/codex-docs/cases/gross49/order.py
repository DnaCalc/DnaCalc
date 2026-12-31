"""An order for six units, with the gross price to be filled by the CLI."""
from dnacalc import Engine

with Engine() as engine:
    book = engine.new_workbook()
    book["A1:B4"] = [["Net each", 100], ["Gross each", None], ["Units", 6], ["Total", None]]
    book["B4"] = "=ROUND(B2*B3,2)"
    sheet = book.application.ActiveSheet
    sheet.get("Range", "A1:B4").ColumnWidth = 17
    sheet.get("Range", "B1:B2").NumberFormat = "0.00"
    sheet.get("Range", "B4").NumberFormat = "0.00"
    book.save("book.xlsx")
