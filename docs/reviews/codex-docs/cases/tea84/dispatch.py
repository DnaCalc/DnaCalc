"""Prepare a dispatch sheet. For each hold the order has a note in column A."""
from dnacalc import Engine

with Engine() as engine:
    book = engine.new_workbook()
    sheet = book.application.ActiveSheet
    book["A1:C4"] = [["Order", "Units", "Bill"], ["Milk", 10, None],
                     ["Tea", 30, None], ["Bread", 20, None]]
    sheet.get("Range", "A1:C5").ColumnWidth = 17
    for row in range(2, 5):
        book[f"C{row}"] = f"=B{row}*75"
    book["A5"] = "Total"
    book["C5"] = "=SUM(C2:C4)"
    sheet.get("Range", "A3").call("AddComment", "HOLD for payment")
    sheet.get("Range", "A4").call("AddComment", "HOLD for inspection")
    sheet.PageSetup.PrintHeadings = True
    sheet.PageSetup.PrintComments = 1
    book.calculate(True)
    book.save("dispatch.xlsx")
