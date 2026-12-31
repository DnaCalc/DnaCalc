import datetime
import dnacalc
from dnacalc.functions import PMT, VALUE

print(round(PMT(0.0925 / 12, 240, -250_000), 2))
with dnacalc.Engine(locale="de-DE", now=datetime.datetime(2026, 12, 24, 9, 30),
                    seed=7, processor="amd") as engine:
    print(engine.TEXT(1234.5, "#.##0,00"), engine.TEXT(engine.TODAY(), "TTTT"), engine.processor)
    book = engine.new_workbook()
    book["A1:B4"] = [["Loan", "Terms"], ["Principal", 250_000], ["Months", 240], ["Rate", 0.0925]]
    book["A5"] = "On statement"
    book["B5"] = '=TEXT(B2,"#.##0")'
    amount = book["B5"]
    print(amount, VALUE(amount), engine.VALUE(amount))
    book["A7:C7"] = [["Payment", "Monthly", "Limit 2.000"]]
    book["A8:A11"] = ["Imported PMT", "Engine PMT", "Sheet PMT", "Number input"]
    book["B8"] = -PMT(book["B4"]/12, book["B3"], amount)
    book["B9"] = -engine.PMT(book["B4"]/12, book["B3"], amount)
    book["B10"] = "=-PMT(B4/12,B3,B5)"
    book["B11"] = -PMT(book["B4"]/12, book["B3"], book["B2"])
    for row in range(8, 12):
        book[f"C{row}"] = f'=IF(B{row}<=2000,"PASS","OVER")'
    cells = lambda address: book.application.get("Range", address)
    cells("A1:C1").ColumnWidth = 20
    cells("A1:B1").Font.Bold = True
    cells("A7:C7").Font.Bold = True
    cells("B2").NumberFormat = "#,##0"
    cells("B4").NumberFormat = "0.00%"
    cells("B8:B11").NumberFormat = "#,##0.00"
    book.calculate(True)
    print(book["A8:C11"])
    book.save("loan.xlsx")
