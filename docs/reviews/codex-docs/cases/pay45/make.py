"""Make two pay forms. Only the duration column's format differs."""
from dnacalc import Engine

with Engine() as engine:
    book = engine.new_workbook()
    book["A1:C1"] = [["Day", "Worked", "Pay"]]
    book["A2:A4"] = ["Mon", "Tue", "Total"]
    book["B4"] = "=SUM(B2:B3)"
    for row in (2, 3, 4):
        book[f"C{row}"] = f"=ROUND(B{row}*24*75,2)"
    area = book.application.get
    area("Range", "A1:C4").ColumnWidth = 19
    area("Range", "B4").NumberFormat = "[h]:mm:ss.000"
    book.save("pay.xlsx")
    area("Range", "B2:B3").NumberFormat = "[h]:mm:ss.000"
    book.save("elapsed.xlsx")
