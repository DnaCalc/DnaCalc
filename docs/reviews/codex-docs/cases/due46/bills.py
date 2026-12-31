from dnacalc import Engine
from datetime import date

with Engine() as engine:
    book = engine.new_workbook()
    book["A1:E1"] = [["Due", "Transferred", "Invoice", "Original late", "Now late"]]
    book["A2:A4"] = [date(2027,3,4), date(2027,4,3), date(2027,4,27)]
    book["C2:C4"] = [750, 450, 125]
    app = book.application
    app.get("Range","A1:E5").ColumnWidth = 16
    app.get("Range","A2:B4").NumberFormat = "yyyy-mm-dd"
    for i in range(2,5):
        for col, source in [("D","A"), ("E","B")]:
            book[col+str(i)] = f"=IF(AND(ISNUMBER({source}{i}),{source}{i}<DATE(2027,1,1)),C{i},0)"
    book["A5"] = "Overdue"
    book["D5"] = "=SUM(D2:D4)"
    book["E5"] = "=SUM(E2:E4)"
    book.calculate(True)
    book.save("invoices.xlsx")
