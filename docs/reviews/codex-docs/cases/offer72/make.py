"""Two versions of one payment planner, with an unchanged standard offer."""
from dnacalc import Engine

with Engine() as engine:
    book = engine.new_workbook()
    book["A1:B3"] = [["Amount", 250000], ["Months", 36], ["Rate", 0.0925]]
    book["A4:A8"] = ["Monthly", "Deposit", "Balloon", "Last payment", "Total paid"]
    book["B5:B6"] = [50000, 0]
    book["B4"] = "=ROUND(PMT(B3/12,B2,B5-B1,B6),2)"
    book["B7"] = "=ROUND(FV(B3/12,B2-1,B4,B5-B1)*(1+B3/12),2)"
    book["B8"] = "=ROUND(B5+B4*(B2-1)+B7,2)"
    sheet = book.application.ActiveSheet
    sheet.get("Range", "A1:B8").ColumnWidth = 18
    sheet.get("Range", "B3").NumberFormat = "0.00%"
    sheet.get("Range", "B4:B8").NumberFormat = "#,##0.00"
    inputs = sheet.get("Range", "B5:B6")
    sheet.Scenarios.call("Add", "Standard", inputs)
    offer = sheet.Scenarios.call("Add", "Low monthly", inputs, [50000, 50000])
    book.calculate(True)
    book.save("old.xlsx")
    offer.call("ChangeScenario", inputs, [50000, 100000])
    book.save("book.xlsx")
