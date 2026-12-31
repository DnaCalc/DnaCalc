"""Use a posted payment, a pending payment and another posted payment."""
from dnacalc import Engine

for name, pending in [("blank", None), ("zero", 0), ("error", "=NA()"),
                      ("empty", '=""'), ("paid", 2250)]:
    with Engine() as engine:
        book = engine.new_workbook()
        sheet = book.application.ActiveSheet
        book["A1:C4"] = [["Order", "Charge", "Paid"], ["Milk", 750, 750],
                         ["Tea", 2250, None], ["Bread", 1500, 1500]]
        book["C3"] = pending
        book["A5"] = "Total"
        book["A6"] = "Still due"
        book["B6"] = "=B5-C5"
        book["E1"] = "=SUM(B2:B4)-SUM(C2:C4)"
        sheet.get("Range", "A1:E6").ColumnWidth = 16
        sheet.get("Range", "A1:E6").RowHeight = 22
        sheet.get("Range", "C2:C4").NumberFormat = '0;-0;;@'
        sheet.PageSetup.PrintArea = "$A$1:$C$6"
        book.calculate(True)
        book.save(name + ".xlsx")
