from dnacalc import Engine
from dnacalc.functions import PMT

for amount in [1200, 1200.50, 1201.50]:
    print(amount, PMT(0, 4, -amount), round(PMT(0, 4, -amount), 2))

with Engine() as engine:
    book = engine.new_workbook()
    book["A1:B3"] = [["Amount", 1200.50], ["Months", 4], ["Rate", 0]]
    book["A4:A8"] = ["Payment", "Amount due", "Received", "Outstanding", "Status"]
    book["B4"] = "=PMT(B3/12, B2, -B1)"
    book["B5"] = "=ROUND(B4,2)"
    book["B6"] = round(book["B4"], 2)
    book["B7"] = "=ROUND(B5-B6,2)"
    book["B8"] = '=IF(B7>0,"Short","Paid")'
    excel = book.application
    excel.get("Range","A1:B8").ColumnWidth = 18
    excel.get("Range","B4:B7").NumberFormat = "#,##0.00"
    payment = engine.formula("=PMT(rate/12, months, -amount)", rate=0, months=4, amount=1200.50)
    print("Quote", round(book["B4"], 2), "Formula", payment.shown("#,##0.00"),
          "Cell", excel.get("Range","B4").Text, book["B8"])
    book.save("python.xlsx")
    book["B6"] = engine.ROUND(book["B4"], 2)
    print("ROUND", book["B6:B8"])
    book.save("rounded.xlsx")
