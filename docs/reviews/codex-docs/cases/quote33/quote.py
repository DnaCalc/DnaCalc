"""Compare the loan rate's last step with the first step of its payment."""
from dnacalc import Engine

for name,setting,fmt in [("whole",True,"0%"),("tenths",True,"0.0%"),
                         ("hundredths",True,"0.00%"),("normal",False,"0%")]:
    with Engine() as engine:
        book = engine.new_workbook()
        book["A1:B7"] = [["Amount",250000],["Months",240],["Rate",None],
                         ["Payment",None],["Total",None],["Base",0.0725],["Margin",0.02]]
        excel = book.application
        excel.get("Range","A1:B7").ColumnWidth = 18
        excel.get("Range","B3").NumberFormat = fmt
        excel.get("Range","B4:B5").NumberFormat = "#,##0.00"
        excel.get("Range","B6:B7").NumberFormat = "0.00%"
        excel.ActiveWorkbook.PrecisionAsDisplayed = setting
        book["B3"] = "=B6+B7"
        book["B4"] = "=PMT(B3/12, B2, -B1)"
        book["B5"] = "=B4*B2"
        book.calculate(True)
        book.save(name+".xlsx")
    with Engine() as engine:
        book = engine.open_workbook(name+".xlsx")
        book.calculate(True)
        print(name,book["B3:B5"])
        for cell in ["B3","B4","B5"]:
            for step in book.steps(cell):
                print("  " * step.depth + step.text, "=", round(step.value, 4))
