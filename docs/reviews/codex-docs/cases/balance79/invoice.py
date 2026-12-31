"""Make a payment entry form for the guide's Budget example."""
from dnacalc import Engine

with Engine() as engine:
    book = engine.new_workbook()
    book["A1:F1"] = [["Order", "Net", "With tax", "Paid", "Balance", "Dispatch"]]
    book["A2"] = "Blue"
    book["D2"] = 0
    book["E2"] = "=ROUND(C2-D2,2)"
    book["F2"] = '=IF(E2>0,"WAIT","RELEASE")'
    book["A4"] = "Tendered"
    book["B4"] = 115
    book["C4"] = "Within bill"
    book["D4"] = "=B4<=C2"
    book["E4"] = "Exact bill"
    book["F4"] = "=B4=C2"
    sheet = book.application.ActiveSheet
    sheet.get("Range", "A1:F4").ColumnWidth = 14
    sheet.get("Range", "A1:F1").Font.Bold = True
    sheet.get("Range", "B2:E2").NumberFormat = "#,##0.00"
    sheet.get("Range", "B4").NumberFormat = "#,##0.00"
    check = sheet.get("Range", "D2").Validation
    for name in ("Budget", "Compare"):
        if name == "Budget":
            check.call("Add", 2, 1, 8, "=C2")
        else:
            check.call("Delete")
            check.call("Add", 7, 1, 1, "=D2<=C2")
        check.ShowError = True
        check.ErrorTitle = "Payment"
        check.ErrorMessage = "Over bill"
        book.save(name + ".xlsx")
